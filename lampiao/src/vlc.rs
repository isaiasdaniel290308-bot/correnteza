#![allow(unsafe_op_in_unsafe_fn)]
//! Ponte mínima com a libVLC 3 (carregada em tempo de execução).
//! O vídeo não vai para uma janela do VLC: cada quadro chega na memória
//! (callbacks "vmem") e o app desenha ele, o que permite o ambient light.

use std::ffi::{c_char, c_float, c_int, c_uint, c_void, CStr, CString};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use libloading::Library;

use crate::config::{AudioCfg, PictureCfg, SubsCfg};

type Inst = c_void;
type Media = c_void;
type Mp = c_void;

#[repr(C)]
struct TrackDesc {
    id: c_int,
    name: *mut c_char,
    next: *mut TrackDesc,
}

/// vlc_list_t do VLC 3: tipo, quantidade e objetos (8 bytes cada)
#[repr(C)]
struct ObjList {
    kind: c_int,
    count: c_int,
    values: *mut *mut c_void,
}

type LockCb = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void;
type UnlockCb = unsafe extern "C" fn(*mut c_void, *mut c_void, *const *mut c_void);
type DisplayCb = unsafe extern "C" fn(*mut c_void, *mut c_void);
type FormatCb = unsafe extern "C" fn(*mut *mut c_void, *mut c_char, *mut c_uint, *mut c_uint, *mut c_uint, *mut c_uint) -> c_uint;
type CleanupCb = unsafe extern "C" fn(*mut c_void);

#[allow(clippy::type_complexity)]
#[allow(dead_code)]
struct Api {
    _lib: Library,
    new: unsafe extern "C" fn(c_int, *const *const c_char) -> *mut Inst,
    media_new_path: unsafe extern "C" fn(*mut Inst, *const c_char) -> *mut Media,
    media_new_location: unsafe extern "C" fn(*mut Inst, *const c_char) -> *mut Media,
    media_add_option: unsafe extern "C" fn(*mut Media, *const c_char),
    media_release: unsafe extern "C" fn(*mut Media),
    mp_new: unsafe extern "C" fn(*mut Inst) -> *mut Mp,
    mp_set_media: unsafe extern "C" fn(*mut Mp, *mut Media),
    mp_play: unsafe extern "C" fn(*mut Mp) -> c_int,
    mp_set_pause: unsafe extern "C" fn(*mut Mp, c_int),
    mp_stop: unsafe extern "C" fn(*mut Mp),
    mp_get_length: unsafe extern "C" fn(*mut Mp) -> i64,
    mp_get_time: unsafe extern "C" fn(*mut Mp) -> i64,
    mp_set_time: unsafe extern "C" fn(*mut Mp, i64),
    mp_get_state: unsafe extern "C" fn(*mut Mp) -> c_int,
    mp_set_rate: unsafe extern "C" fn(*mut Mp, c_float) -> c_int,
    mp_is_seekable: unsafe extern "C" fn(*mut Mp) -> c_int,
    audio_set_volume: unsafe extern "C" fn(*mut Mp, c_int) -> c_int,
    audio_set_mute: unsafe extern "C" fn(*mut Mp, c_int),
    audio_get_track_description: unsafe extern "C" fn(*mut Mp) -> *mut TrackDesc,
    audio_get_track: unsafe extern "C" fn(*mut Mp) -> c_int,
    audio_set_track: unsafe extern "C" fn(*mut Mp, c_int) -> c_int,
    video_get_spu_description: unsafe extern "C" fn(*mut Mp) -> *mut TrackDesc,
    video_get_spu: unsafe extern "C" fn(*mut Mp) -> c_int,
    video_set_spu: unsafe extern "C" fn(*mut Mp, c_int) -> c_int,
    video_set_spu_delay: unsafe extern "C" fn(*mut Mp, i64) -> c_int,
    audio_set_delay: unsafe extern "C" fn(*mut Mp, i64) -> c_int,
    track_list_release: unsafe extern "C" fn(*mut TrackDesc),
    add_slave: unsafe extern "C" fn(*mut Mp, c_int, *const c_char, bool) -> c_int,
    set_callbacks: unsafe extern "C" fn(*mut Mp, Option<LockCb>, Option<UnlockCb>, Option<DisplayCb>, *mut c_void),
    set_format_callbacks: unsafe extern "C" fn(*mut Mp, Option<FormatCb>, Option<CleanupCb>),
    errmsg: unsafe extern "C" fn() -> *const c_char,
    set_hwnd: Option<unsafe extern "C" fn(*mut Mp, *mut c_void)>,
    set_xwindow: Option<unsafe extern "C" fn(*mut Mp, u32)>,
    set_key_input: unsafe extern "C" fn(*mut Mp, c_uint),
    set_mouse_input: unsafe extern "C" fn(*mut Mp, c_uint),
    take_snapshot: unsafe extern "C" fn(*mut Mp, c_uint, *const c_char, c_uint, c_uint) -> c_int,
    video_get_size: unsafe extern "C" fn(*mut Mp, c_uint, *mut c_uint, *mut c_uint) -> c_int,
    set_crop: unsafe extern "C" fn(*mut Mp, *const c_char),
    video_get_track: unsafe extern "C" fn(*mut Mp) -> c_int,
    video_set_track: unsafe extern "C" fn(*mut Mp, c_int) -> c_int,
    next_frame: unsafe extern "C" fn(*mut Mp),
    adjust_int: unsafe extern "C" fn(*mut Mp, c_uint, c_int),
    adjust_float: unsafe extern "C" fn(*mut Mp, c_uint, c_float),
    eq_new: unsafe extern "C" fn() -> *mut c_void,
    eq_release: unsafe extern "C" fn(*mut c_void),
    eq_preamp: unsafe extern "C" fn(*mut c_void, c_float) -> c_int,
    eq_amp: unsafe extern "C" fn(*mut c_void, c_float, c_uint) -> c_int,
    eq_set: unsafe extern "C" fn(*mut Mp, *mut c_void) -> c_int,
    /// libvlccore: variáveis internas (margem e estilo da legenda, línguas)
    var_create: Option<unsafe extern "C" fn(*mut Mp, *const c_char, c_int) -> c_int>,
    list_children: Option<unsafe extern "C" fn(*mut c_void) -> *mut ObjList>,
    list_release: Option<unsafe extern "C" fn(*mut ObjList)>,
    var_type: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int>,
    var_set: Option<unsafe extern "C" fn(*mut Mp, *const c_char, c_int, i64) -> c_int>,
}

macro_rules! sym {
    ($lib:expr, $name:literal) => {
        *$lib
            .get(concat!($name, "\0").as_bytes())
            .map_err(|e| format!("libVLC sem {}: {}", $name, e))?
    };
}

/// Função do libvlccore (fica ao lado do libvlc)
unsafe fn core_sym<T: Copy>(libvlc: &std::path::Path, name: &[u8]) -> Option<T> {
    let names: Vec<std::path::PathBuf> = if cfg!(windows) {
        vec![libvlc.with_file_name("libvlccore.dll")]
    } else {
        vec!["libvlccore.so.9".into(), "libvlccore.so".into()]
    };
    for n in names {
        if let Ok(lib) = unsafe { Library::new(&n) } {
            let f = unsafe { lib.get::<T>(name) }.ok().map(|f| *f);
            std::mem::forget(lib);
            if f.is_some() {
                return f;
            }
        }
    }
    None
}

impl Api {
    fn load() -> Result<Api, String> {
        let candidates: Vec<std::path::PathBuf> = if cfg!(windows) {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_default();
            vec![
                exe_dir.join("vlc").join("libvlc.dll"),
                exe_dir.join("libvlc.dll"),
                "C:\\Program Files\\VideoLAN\\VLC\\libvlc.dll".into(),
            ]
        } else if cfg!(target_os = "macos") {
            vec!["/Applications/VLC.app/Contents/MacOS/lib/libvlc.dylib".into(), "libvlc.dylib".into()]
        } else {
            vec!["libvlc.so.5".into(), "libvlc.so".into()]
        };
        let mut last = String::new();
        for c in candidates {
            if cfg!(windows) && !c.exists() {
                continue;
            }
            // No Windows a libvlccore.dll fica ao lado: carrega de lá primeiro
            #[cfg(windows)]
            unsafe {
                if let Some(dir) = c.parent() {
                    let core = dir.join("libvlccore.dll");
                    if core.exists() {
                        std::mem::forget(Library::new(&core));
                    }
                }
            }
            match unsafe { Library::new(&c) } {
                Ok(lib) => unsafe {
                    return Ok(Api {
                        new: sym!(lib, "libvlc_new"),
                        media_new_path: sym!(lib, "libvlc_media_new_path"),
                        media_new_location: sym!(lib, "libvlc_media_new_location"),
                        media_add_option: sym!(lib, "libvlc_media_add_option"),
                        media_release: sym!(lib, "libvlc_media_release"),
                        mp_new: sym!(lib, "libvlc_media_player_new"),
                        mp_set_media: sym!(lib, "libvlc_media_player_set_media"),
                        mp_play: sym!(lib, "libvlc_media_player_play"),
                        mp_set_pause: sym!(lib, "libvlc_media_player_set_pause"),
                        mp_stop: sym!(lib, "libvlc_media_player_stop"),
                        mp_get_length: sym!(lib, "libvlc_media_player_get_length"),
                        mp_get_time: sym!(lib, "libvlc_media_player_get_time"),
                        mp_set_time: sym!(lib, "libvlc_media_player_set_time"),
                        mp_get_state: sym!(lib, "libvlc_media_player_get_state"),
                        mp_set_rate: sym!(lib, "libvlc_media_player_set_rate"),
                        mp_is_seekable: sym!(lib, "libvlc_media_player_is_seekable"),
                        audio_set_volume: sym!(lib, "libvlc_audio_set_volume"),
                        audio_set_mute: sym!(lib, "libvlc_audio_set_mute"),
                        audio_get_track_description: sym!(lib, "libvlc_audio_get_track_description"),
                        audio_get_track: sym!(lib, "libvlc_audio_get_track"),
                        audio_set_track: sym!(lib, "libvlc_audio_set_track"),
                        video_get_spu_description: sym!(lib, "libvlc_video_get_spu_description"),
                        video_get_spu: sym!(lib, "libvlc_video_get_spu"),
                        video_set_spu: sym!(lib, "libvlc_video_set_spu"),
                        video_set_spu_delay: sym!(lib, "libvlc_video_set_spu_delay"),
                        audio_set_delay: sym!(lib, "libvlc_audio_set_delay"),
                        track_list_release: sym!(lib, "libvlc_track_description_list_release"),
                        add_slave: sym!(lib, "libvlc_media_player_add_slave"),
                        set_callbacks: sym!(lib, "libvlc_video_set_callbacks"),
                        set_format_callbacks: sym!(lib, "libvlc_video_set_format_callbacks"),
                        errmsg: sym!(lib, "libvlc_errmsg"),
                        set_hwnd: lib.get(b"libvlc_media_player_set_hwnd\0").ok().map(|f| *f),
                        set_xwindow: lib.get(b"libvlc_media_player_set_xwindow\0").ok().map(|f| *f),
                        set_key_input: sym!(lib, "libvlc_video_set_key_input"),
                        set_mouse_input: sym!(lib, "libvlc_video_set_mouse_input"),
                        take_snapshot: sym!(lib, "libvlc_video_take_snapshot"),
                        video_get_size: sym!(lib, "libvlc_video_get_size"),
                        set_crop: sym!(lib, "libvlc_video_set_crop_geometry"),
                        video_get_track: sym!(lib, "libvlc_video_get_track"),
                        video_set_track: sym!(lib, "libvlc_video_set_track"),
                        next_frame: sym!(lib, "libvlc_media_player_next_frame"),
                        adjust_int: sym!(lib, "libvlc_video_set_adjust_int"),
                        adjust_float: sym!(lib, "libvlc_video_set_adjust_float"),
                        eq_new: sym!(lib, "libvlc_audio_equalizer_new"),
                        eq_release: sym!(lib, "libvlc_audio_equalizer_release"),
                        eq_preamp: sym!(lib, "libvlc_audio_equalizer_set_preamp"),
                        eq_amp: sym!(lib, "libvlc_audio_equalizer_set_amp_at_index"),
                        eq_set: sym!(lib, "libvlc_media_player_set_equalizer"),
                        var_create: core_sym(&c, b"var_Create\0"),
                        list_children: core_sym(&c, b"vlc_list_children\0"),
                        list_release: core_sym(&c, b"vlc_list_release\0"),
                        var_type: core_sym(&c, b"var_Type\0"),
                        var_set: core_sym(&c, b"var_SetChecked\0"),
                        _lib: lib,
                    });
                },
                Err(e) => last = e.to_string(),
            }
        }
        Err(format!("Não achei a libVLC ({})", last))
    }
}

// ---------------- quadros ----------------

/// Lado do quadro reduzido usado no ambient light
pub const AMB_W: usize = 32;
pub const AMB_H: usize = 18;

/// Formatos que a GPU sabe desenhar. Pedimos ao VLC o mesmo formato que o
/// decodificador produz, para ele não converter nada no processador.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fourcc {
    Rgba,
    Nv12,
    P010,
    I420,
    I0AL,
}

impl Fourcc {
    fn code(self) -> &'static [u8; 4] {
        match self {
            Fourcc::Rgba => b"RGBA",
            Fourcc::Nv12 => b"NV12",
            Fourcc::P010 => b"P010",
            Fourcc::I420 => b"I420",
            Fourcc::I0AL => b"I0AL",
        }
    }
    pub fn is_10bit(self) -> bool {
        matches!(self, Fourcc::P010 | Fourcc::I0AL)
    }
    /// Escolhe o formato a pedir a partir do que o decodificador oferece
    fn choose(src: &[u8; 4]) -> Fourcc {
        match src {
            b"NV12" => Fourcc::Nv12,
            b"P010" | b"P016" | b"NV16" => Fourcc::P010,
            b"I0AL" | b"I0AB" | b"I2AL" | b"I4AL" | b"I09L" | b"I42N" => Fourcc::I0AL,
            _ => {
                let s = String::from_utf8_lossy(src).to_uppercase();
                if s.contains("10") || s.contains("AL") {
                    Fourcc::P010
                } else {
                    Fourcc::I420
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub fourcc: Fourcc,
    pub width: usize,
    pub height: usize,
    pub planes: usize,
    pub semi_planar: bool,
    pub bytes_per_sample: usize,
    pub pitch: [usize; 3],
    pub plane_w: [usize; 3],
    pub plane_h: [usize; 3],
    pub offset: [usize; 3],
    pub total: usize,
}

impl Layout {
    fn new(fourcc: Fourcc, w: usize, h: usize) -> Layout {
        let bps = if fourcc.is_10bit() { 2 } else { 1 };
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let align = |v: usize| v.div_ceil(32) * 32;
        let mut l = Layout {
            fourcc,
            width: w,
            height: h,
            planes: 0,
            semi_planar: false,
            bytes_per_sample: bps,
            pitch: [0; 3],
            plane_w: [0; 3],
            plane_h: [0; 3],
            offset: [0; 3],
            total: 0,
        };
        match fourcc {
            Fourcc::Rgba => {
                l.planes = 1;
                l.pitch = [align(w * 4), 0, 0];
                l.plane_w = [w, 0, 0];
                l.plane_h = [h, 0, 0];
            }
            Fourcc::Nv12 | Fourcc::P010 => {
                l.planes = 2;
                l.semi_planar = true;
                l.pitch = [align(w * bps), align(cw * 2 * bps), 0];
                l.plane_w = [w, cw, 0];
                l.plane_h = [h, ch, 0];
            }
            Fourcc::I420 | Fourcc::I0AL => {
                l.planes = 3;
                l.pitch = [align(w * bps), align(cw * bps), align(cw * bps)];
                l.plane_w = [w, cw, cw];
                l.plane_h = [h, ch, ch];
            }
        }
        let mut off = 0;
        for i in 0..l.planes {
            l.offset[i] = off;
            off += l.pitch[i] * l.plane_h[i];
        }
        l.total = off;
        l
    }
}

pub struct VideoFrame {
    pub layout: Layout,
    pub data: Vec<u8>,
}

/// Troca de quadros sem cópia: o VLC escreve num buffer livre, entrega pronto,
/// a interface pega o mais novo e devolve o buffer usado para reaproveitar.
struct Shared {
    layout: Mutex<Option<Layout>>,
    pool: Mutex<Vec<Vec<u8>>>,
    writing: Mutex<Vec<(usize, Vec<u8>)>>,
    ready: Mutex<Option<VideoFrame>>,
    ambient: Mutex<(Vec<u8>, u64)>,
    last_amb: Mutex<Instant>,
    hdr_hint: std::sync::atomic::AtomicBool,
    amb_every: std::sync::atomic::AtomicU32,
    on_frame: Box<dyn Fn() + Send + Sync>,
}

unsafe extern "C" fn cb_format(
    opaque: *mut *mut c_void,
    chroma: *mut c_char,
    width: *mut c_uint,
    height: *mut c_uint,
    pitches: *mut c_uint,
    lines: *mut c_uint,
) -> c_uint {
    let shared = &*(*opaque as *const Shared);
    let (mut w, mut h) = (*width as usize, *height as usize);
    if w == 0 || h == 0 {
        return 0;
    }
    if w > 1920 {
        h = (h * 1920 / w) & !1;
        w = 1920;
        *width = w as c_uint;
        *height = h as c_uint;
    }
    let mut src = [0u8; 4];
    std::ptr::copy_nonoverlapping(chroma as *const u8, src.as_mut_ptr(), 4);
    let mut fourcc = Fourcc::Rgba;
    let _ = Fourcc::choose(&src);
    // para testes: LAMPIAO_FOURCC=NV12|P010|I420|I0AL força o formato pedido ao VLC
    if let Ok(f) = std::env::var("LAMPIAO_FOURCC") {
        fourcc = match f.as_str() {
            "NV12" => Fourcc::Nv12,
            "P010" => Fourcc::P010,
            "I420" => Fourcc::I420,
            "I0AL" => Fourcc::I0AL,
            _ => fourcc,
        };
    }
    if std::env::var_os("LAMPIAO_DEBUG").is_some() {
        eprintln!("[lampiao] decodificador entrega {:?}, pedido {:?}, {}x{}", String::from_utf8_lossy(&src), fourcc, w, h);
    }
    let l = Layout::new(fourcc, w, h);
    std::ptr::copy_nonoverlapping(fourcc.code().as_ptr() as *const c_char, chroma, 4);
    for i in 0..l.planes {
        *pitches.add(i) = l.pitch[i] as c_uint;
        *lines.add(i) = l.plane_h[i] as c_uint;
    }
    *shared.layout.lock().unwrap() = Some(l);
    shared.pool.lock().unwrap().clear();
    1
}

unsafe extern "C" fn cb_cleanup(_opaque: *mut c_void) {}

unsafe extern "C" fn cb_lock(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    let shared = &*(opaque as *const Shared);
    let Some(l) = *shared.layout.lock().unwrap() else {
        return std::ptr::null_mut();
    };
    let mut buf = shared
        .pool
        .lock()
        .unwrap()
        .pop()
        .filter(|b| b.len() == l.total)
        .unwrap_or_else(|| vec![0u8; l.total]);
    let base = buf.as_mut_ptr();
    for i in 0..l.planes {
        *planes.add(i) = base.add(l.offset[i]) as *mut c_void;
    }
    let id = base as usize;
    shared.writing.lock().unwrap().push((id, buf));
    id as *mut c_void
}

unsafe extern "C" fn cb_unlock(_opaque: *mut c_void, _pic: *mut c_void, _planes: *const *mut c_void) {}

unsafe extern "C" fn cb_display(opaque: *mut c_void, pic: *mut c_void) {
    let shared = &*(opaque as *const Shared);
    let Some(l) = *shared.layout.lock().unwrap() else { return };
    let id = pic as usize;
    let buf = {
        let mut w = shared.writing.lock().unwrap();
        let Some(i) = w.iter().position(|(k, _)| *k == id) else { return };
        w.swap_remove(i).1
    };
    if buf.len() != l.total {
        return;
    }
    {
        let mut last = shared.last_amb.lock().unwrap();
        if last.elapsed().as_millis() as u32 + 4 >= shared.amb_every.load(std::sync::atomic::Ordering::Relaxed) {
            *last = Instant::now();
            let hdr = l.fourcc.is_10bit() && (shared.hdr_hint.load(std::sync::atomic::Ordering::Relaxed) || l.height >= 2000);
            let small = downscale_yuv(&buf, &l, hdr);
            let mut a = shared.ambient.lock().unwrap();
            a.0 = small;
            a.1 += 1;
        }
    }
    let old = shared.ready.lock().unwrap().replace(VideoFrame { layout: l, data: buf });
    if let Some(o) = old {
        // a interface não pegou o anterior a tempo: reaproveita
        shared.pool.lock().unwrap().push(o.data);
    }
    (shared.on_frame)();
}

/// Reduz o quadro YUV para AMB_W x AMB_H em RGB (para o brilho em volta)
fn downscale_yuv(buf: &[u8], l: &Layout, hdr: bool) -> Vec<u8> {
    if l.fourcc == Fourcc::Rgba {
        return downscale_rgba(&buf[..l.pitch[0] * l.height], l.width, l.height, l.pitch[0]);
    }
    let bps = l.bytes_per_sample;
    let sample = |plane: usize, x: usize, y: usize, comp: usize| -> f32 {
        let comps = if l.semi_planar && plane == 1 { 2 } else { 1 };
        let i = l.offset[plane] + y * l.pitch[plane] + (x * comps + comp) * bps;
        if bps == 1 {
            buf[i] as f32 / 255.0
        } else {
            let v = u16::from_le_bytes([buf[i], buf[i + 1]]) as f32;
            if l.fourcc == Fourcc::I0AL { v / 1023.0 } else { v / 65535.0 }
        }
    };
    let (kr, kb) = if hdr || l.height >= 2000 {
        (0.2627, 0.0593)
    } else if l.height >= 600 {
        (0.2126, 0.0722)
    } else {
        (0.299, 0.114)
    };
    let mut out = vec![0u8; AMB_W * AMB_H * 4];
    for by in 0..AMB_H {
        for bx in 0..AMB_W {
            let (mut r, mut g, mut b) = (0f32, 0f32, 0f32);
            let n = 3;
            for sy in 0..n {
                for sx in 0..n {
                    let x = ((bx * n + sx) * 2 + 1) * l.width / (AMB_W * n * 2);
                    let y = ((by * n + sy) * 2 + 1) * l.height / (AMB_H * n * 2);
                    let yv = (sample(0, x, y, 0) - 16.0 / 255.0) * 255.0 / 219.0;
                    let (u, v) = if l.semi_planar {
                        (sample(1, x / 2, y / 2, 0), sample(1, x / 2, y / 2, 1))
                    } else {
                        (sample(1, x / 2, y / 2, 0), sample(2, x / 2, y / 2, 0))
                    };
                    let (cb, cr) = ((u - 0.5) * 255.0 / 224.0, (v - 0.5) * 255.0 / 224.0);
                    let kg = 1.0 - kr - kb;
                    let rr = yv + 2.0 * (1.0 - kr) * cr;
                    let bb = yv + 2.0 * (1.0 - kb) * cb;
                    let gg = (yv - kr * rr - kb * bb) / kg;
                    r += rr;
                    g += gg;
                    b += bb;
                }
            }
            let k = (n * n) as f32;
            let mut px = [r / k, g / k, b / k];
            if hdr {
                // aproximação simples do PQ para o brilho (não precisa ser exata)
                for c in px.iter_mut() {
                    *c = (c.max(0.0) * 1.6).powf(1.35).min(1.0);
                }
            }
            let o = (by * AMB_W + bx) * 4;
            out[o] = (px[0].clamp(0.0, 1.0) * 255.0) as u8;
            out[o + 1] = (px[1].clamp(0.0, 1.0) * 255.0) as u8;
            out[o + 2] = (px[2].clamp(0.0, 1.0) * 255.0) as u8;
            out[o + 3] = 255;
        }
    }
    out
}

/// Média de blocos de uma imagem RGB(A): reduz para AMB_W x AMB_H
pub fn downscale_rgba(src: &[u8], w: usize, h: usize, pitch: usize) -> Vec<u8> {
    let bpp = if w > 0 && pitch >= w * 4 { 4 } else { 3 };
    let mut out = vec![0u8; AMB_W * AMB_H * 4];
    for by in 0..AMB_H {
        let y0 = by * h / AMB_H;
        let y1 = ((by + 1) * h / AMB_H).max(y0 + 1).min(h);
        for bx in 0..AMB_W {
            let x0 = bx * w / AMB_W;
            let x1 = ((bx + 1) * w / AMB_W).max(x0 + 1).min(w);
            let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
            let step = ((x1 - x0) / 6).max(1);
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    let i = y * pitch + x * bpp;
                    if i + 2 < src.len() {
                        r += src[i] as u64;
                        g += src[i + 1] as u64;
                        b += src[i + 2] as u64;
                        n += 1;
                    }
                    x += step;
                }
                y += ((y1 - y0) / 6).max(1);
            }
            let o = (by * AMB_W + bx) * 4;
            if n > 0 {
                out[o] = (r / n) as u8;
                out[o + 1] = (g / n) as u8;
                out[o + 2] = (b / n) as u8;
            }
            out[o + 3] = 255;
        }
    }
    out
}

// ---------------- player ----------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Idle,
    Opening,
    Buffering,
    Playing,
    Paused,
    Stopped,
    Ended,
    Error,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: i32,
    pub name: String,
}

pub struct Player {
    api: Arc<Api>,
    inst: *mut Inst,
    mp: *mut Mp,
    shared: *const Shared,
}

unsafe impl Send for Player {}
unsafe impl Sync for Player {}

impl Player {
    /// `window`: Some(id) = o VLC desenha direto nessa janela (HWND/XID), como o VLC normal.
    /// None = modo compatível: os quadros chegam na memória e o app desenha.
    pub fn new(window: Option<u64>, on_frame: impl Fn() + Send + Sync + 'static) -> Result<Player, String> {
        let api = Arc::new(Api::load()?);
        let vout = std::env::var("LAMPIAO_VOUT").ok().map(|v| format!("--vout={}", v));
        let mut list: Vec<&str> = vec![
            "--no-video-title-show",
            "--no-stats",
            if std::env::var_os("LAMPIAO_DEBUG").is_some() { "-vv" } else { "--quiet" },
            "--no-osd",
            "--no-snapshot-preview",
            "--snapshot-format=png",
            "--network-caching=1500",
            "--file-caching=600",
            "--avcodec-hw=any",
        ];
        // modo noite: levanta as falas e segura os picos (o filtro em si liga em set_sound)
        list.extend(["--compressor-threshold=-24", "--compressor-ratio=6", "--compressor-makeup-gain=7", "--compressor-attack=5"]);
        if let Some(v) = &vout {
            list.push(v);
        }
        let args: Vec<CString> = list
        .iter()
        .map(|s| CString::new(*s).unwrap())
        .collect();
        let argv: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        unsafe {
            let inst = (api.new)(argv.len() as c_int, argv.as_ptr());
            if inst.is_null() {
                let msg = CStr::from_ptr((api.errmsg)()).to_string_lossy().to_string();
                return Err(format!("libVLC não iniciou: {}", msg));
            }
            let mp = (api.mp_new)(inst);
            let shared = Box::into_raw(Box::new(Shared {
                layout: Mutex::new(None),
                pool: Mutex::new(Vec::new()),
                writing: Mutex::new(Vec::new()),
                ready: Mutex::new(None),
                ambient: Mutex::new((vec![0; AMB_W * AMB_H * 4], 0)),
                last_amb: Mutex::new(Instant::now()),
                hdr_hint: std::sync::atomic::AtomicBool::new(false),
                amb_every: std::sync::atomic::AtomicU32::new(33),
                on_frame: Box::new(on_frame),
            }));
            match window {
                Some(id) => {
                    (api.set_key_input)(mp, 0);
                    (api.set_mouse_input)(mp, 0);
                    if cfg!(windows) {
                        if let Some(f) = api.set_hwnd {
                            f(mp, id as usize as *mut c_void);
                        }
                    } else if let Some(f) = api.set_xwindow {
                        f(mp, id as u32);
                    }
                }
                None => {
                    (api.set_format_callbacks)(mp, Some(cb_format), Some(cb_cleanup));
                    (api.set_callbacks)(mp, Some(cb_lock), Some(cb_unlock), Some(cb_display), shared as *mut c_void);
                }
            }
            Ok(Player { api, inst, mp, shared })
        }
    }

    /// Caminho local ou URL (http://, file://)
    pub fn open(&self, target: &str, start_ms: i64) -> Result<(), String> {
        let is_url = target.contains("://");
        let c = CString::new(target).map_err(|e| e.to_string())?;
        unsafe {
            let m = if is_url {
                (self.api.media_new_location)(self.inst, c.as_ptr())
            } else {
                (self.api.media_new_path)(self.inst, c.as_ptr())
            };
            if m.is_null() {
                return Err("Não consegui abrir esse arquivo".into());
            }
            if start_ms > 0 {
                let opt = CString::new(format!(":start-time={:.2}", start_ms as f64 / 1000.0)).unwrap();
                (self.api.media_add_option)(m, opt.as_ptr());
            }
            (self.api.mp_set_media)(self.mp, m);
            (self.api.media_release)(m);
            if (self.api.mp_play)(self.mp) != 0 {
                return Err("O VLC não conseguiu tocar".into());
            }
        }
        Ok(())
    }

    /// Miniatura do quadro atual em PNG (modo janela nativa, para o ambient light)
    pub fn snapshot(&self, path: &Path, width: u32) -> bool {
        let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else { return false };
        unsafe { (self.api.take_snapshot)(self.mp, 0, c.as_ptr(), width, 0) == 0 }
    }

    /// Variável interna do VLC no player; a saída de vídeo, o texto e o som herdam dele
    fn var(&self, name: &str, kind: c_int, raw: i64) -> bool {
        let (Some(create), Some(set)) = (self.api.var_create, self.api.var_set) else { return false };
        let name = CString::new(name).unwrap();
        unsafe {
            create(self.mp, name.as_ptr(), kind);
            set(self.mp, name.as_ptr(), kind, raw) == 0
        }
    }
    fn var_int(&self, name: &str, v: i64) -> bool {
        self.var(name, 0x30, v)
    }
    fn var_bool(&self, name: &str, v: bool) -> bool {
        self.var(name, 0x20, v as i64)
    }
    fn var_str(&self, name: &str, v: &str) -> bool {
        let Ok(c) = CString::new(v) else { return false };
        // o VLC faz a própria cópia do texto
        self.var(name, 0x40, c.as_ptr() as usize as i64)
    }

    /// Sobe a legenda `px` pixels (do arquivo). Vale quando a saída de vídeo é recriada.
    pub fn set_sub_margin(&self, px: i32) -> bool {
        self.var_int("sub-margin", px as i64)
    }

    pub fn set_sub_style(&self, c: &SubsCfg) {
        let d = SubsCfg::default();
        let c = if c.custom { c } else { &d };
        let rgb = |c: [u8; 3]| ((c[0] as i64) << 16) | ((c[1] as i64) << 8) | c[2] as i64;
        self.var_int("sub-text-scale", c.scale as i64);
        self.var_int("freetype-color", rgb(c.color));
        self.var_bool("freetype-bold", c.bold);
        self.var_int("freetype-outline-thickness", c.outline as i64);
        self.var_int("freetype-background-opacity", (c.background.clamp(0.0, 1.0) * 255.0) as i64);
    }

    pub fn set_languages(&self, audio: &str, subs: &str) {
        self.var_str("audio-language", audio);
        self.var_str("sub-language", subs);
    }

    /// Recria a saída de vídeo para valer agora o que só é lido ao criar (legenda)
    pub fn restart_video(&self) {
        unsafe {
            let t = (self.api.video_get_track)(self.mp);
            if t >= 0 {
                (self.api.video_set_track)(self.mp, -1);
                (self.api.video_set_track)(self.mp, t);
                // recomeça do quadro-chave mais próximo (sem imagem quebrada)
                let now = (self.api.mp_get_time)(self.mp);
                if now > 0 {
                    (self.api.mp_set_time)(self.mp, now);
                }
            }
        }
    }

    pub fn set_picture(&self, c: &PictureCfg) {
        unsafe {
            (self.api.adjust_int)(self.mp, 0, c.adjust as c_int);
            if c.adjust {
                for (i, v) in [(1, c.contrast), (2, c.brightness), (3, c.hue), (4, c.saturation), (5, c.gamma)] {
                    (self.api.adjust_float)(self.mp, i, v);
                }
            }
        }
    }

    /// Equalizador e modo noite, na hora
    pub fn set_sound(&self, c: &AudioCfg) {
        unsafe {
            if !c.eq {
                (self.api.eq_set)(self.mp, std::ptr::null_mut());
            } else {
                let e = (self.api.eq_new)();
                if e.is_null() {
                    return;
                }
                // no VLC, 12 dB de ganho é o volume original
                (self.api.eq_preamp)(e, (c.preamp + 12.0).clamp(-20.0, 20.0));
                for (i, b) in c.bands.iter().enumerate() {
                    (self.api.eq_amp)(e, *b, i as c_uint);
                }
                (self.api.eq_set)(self.mp, e);
                (self.api.eq_release)(e);
            }
            // a libVLC só sabe ligar o equalizador; o compressor entra direto na saída de som,
            // que é o filho do player que tem a variável "audio-filter"
            let (Some(children), Some(release), Some(kind), Some(set)) = (self.api.list_children, self.api.list_release, self.api.var_type, self.api.var_set) else { return };
            let filters = match (c.eq, c.night) {
                (true, true) => c"equalizer:compressor",
                (true, false) => c"equalizer",
                (false, true) => c"compressor",
                (false, false) => c"",
            };
            let name = c"audio-filter";
            let list = children(self.mp);
            if list.is_null() {
                return;
            }
            for i in 0..(*list).count.max(0) as usize {
                let obj = *(*list).values.add(i);
                if !obj.is_null() && kind(obj, name.as_ptr()) & 0xF0 == 0x40 {
                    set(obj, name.as_ptr(), 0x40, filters.as_ptr() as usize as i64);
                }
            }
            release(list);
        }
    }

    pub fn next_frame(&self) {
        unsafe { (self.api.next_frame)(self.mp) }
    }

    /// Leituras por segundo para a luz, no modo compatível
    pub fn set_light_rate(&self, per_sec: f32) {
        let ms = (1000.0 / per_sec.clamp(2.0, 60.0)) as u32;
        unsafe { (*self.shared).amb_every.store(ms, std::sync::atomic::Ordering::Relaxed) }
    }

    /// Tamanho do vídeo (modo janela nativa)
    pub fn video_size(&self) -> Option<(u32, u32)> {
        let (mut w, mut h) = (0u32, 0u32);
        let ok = unsafe { (self.api.video_get_size)(self.mp, 0, &mut w, &mut h) } == 0;
        (ok && w > 0 && h > 0).then_some((w, h))
    }

    /// Quadro mais novo, se chegou algum desde a última vez
    pub fn take_frame(&self) -> Option<VideoFrame> {
        unsafe { (*self.shared).ready.lock().unwrap().take() }
    }

    /// Devolve um buffer já desenhado para o VLC reaproveitar
    pub fn recycle(&self, data: Vec<u8>) {
        let s = unsafe { &*self.shared };
        let mut pool = s.pool.lock().unwrap();
        if pool.len() < 4 {
            pool.push(data);
        }
    }

    pub fn ambient(&self) -> (Vec<u8>, u64) {
        unsafe { (*self.shared).ambient.lock().unwrap().clone() }
    }

    /// O nome do arquivo indica HDR (ex.: "HDR", "2160p")
    pub fn set_hdr_hint(&self, v: bool) {
        unsafe { (*self.shared).hdr_hint.store(v, std::sync::atomic::Ordering::Relaxed) }
    }

    pub fn is_hdr(&self) -> bool {
        let s = unsafe { &*self.shared };
        match *s.layout.lock().unwrap() {
            Some(l) if l.fourcc != Fourcc::Rgba => l.fourcc.is_10bit() && (s.hdr_hint.load(std::sync::atomic::Ordering::Relaxed) || l.height >= 2000),
            _ => false,
        }
    }

    pub fn set_pause(&self, pause: bool) {
        unsafe { (self.api.mp_set_pause)(self.mp, pause as c_int) }
    }
    pub fn stop(&self) {
        unsafe { (self.api.mp_stop)(self.mp) }
    }
    pub fn length_ms(&self) -> i64 {
        unsafe { (self.api.mp_get_length)(self.mp) }
    }
    pub fn time_ms(&self) -> i64 {
        unsafe { (self.api.mp_get_time)(self.mp) }
    }
    pub fn seek_ms(&self, t: i64) {
        unsafe { (self.api.mp_set_time)(self.mp, t.max(0)) }
    }
    #[allow(dead_code)]
    pub fn seekable(&self) -> bool {
        unsafe { (self.api.mp_is_seekable)(self.mp) != 0 }
    }
    pub fn state(&self) -> State {
        match unsafe { (self.api.mp_get_state)(self.mp) } {
            1 => State::Opening,
            2 => State::Buffering,
            3 => State::Playing,
            4 => State::Paused,
            5 => State::Stopped,
            6 => State::Ended,
            7 => State::Error,
            _ => State::Idle,
        }
    }
    pub fn set_rate(&self, r: f32) {
        unsafe { (self.api.mp_set_rate)(self.mp, r) };
    }
    /// 0..=200
    pub fn set_volume(&self, v: i32) {
        unsafe { (self.api.audio_set_volume)(self.mp, v.clamp(0, 200)) };
    }
    pub fn set_mute(&self, m: bool) {
        unsafe { (self.api.audio_set_mute)(self.mp, m as c_int) }
    }
    pub fn set_sub_delay_ms(&self, ms: i64) {
        unsafe { (self.api.video_set_spu_delay)(self.mp, ms * 1000) };
    }
    pub fn set_audio_delay_ms(&self, ms: i64) {
        unsafe { (self.api.audio_set_delay)(self.mp, ms * 1000) };
    }

    fn tracks(&self, list: *mut TrackDesc) -> Vec<Track> {
        let mut out = Vec::new();
        let mut p = list;
        unsafe {
            while !p.is_null() {
                let name = if (*p).name.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr((*p).name).to_string_lossy().to_string()
                };
                out.push(Track { id: (*p).id, name });
                p = (*p).next;
            }
            if !list.is_null() {
                (self.api.track_list_release)(list);
            }
        }
        out
    }

    pub fn audio_tracks(&self) -> Vec<Track> {
        self.tracks(unsafe { (self.api.audio_get_track_description)(self.mp) })
    }
    pub fn audio_track(&self) -> i32 {
        unsafe { (self.api.audio_get_track)(self.mp) }
    }
    pub fn set_audio_track(&self, id: i32) {
        unsafe { (self.api.audio_set_track)(self.mp, id) };
    }
    pub fn sub_tracks(&self) -> Vec<Track> {
        self.tracks(unsafe { (self.api.video_get_spu_description)(self.mp) })
    }
    pub fn sub_track(&self) -> i32 {
        unsafe { (self.api.video_get_spu)(self.mp) }
    }
    pub fn set_sub_track(&self, id: i32) {
        unsafe { (self.api.video_set_spu)(self.mp, id) };
    }
    pub fn add_subtitle_file(&self, path: &Path) {
        let uri = path_to_uri(path);
        if let Ok(c) = CString::new(uri) {
            unsafe { (self.api.add_slave)(self.mp, 0, c.as_ptr(), true) };
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            (self.api.mp_stop)(self.mp);
        }
        // instância e quadros ficam vivos até o fim do processo (o app está fechando)
    }
}

pub fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if s.starts_with('/') { "file://" } else { "file:///" });
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
