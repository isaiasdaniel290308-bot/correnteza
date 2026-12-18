#![allow(unsafe_op_in_unsafe_fn)]
//! Ponte mínima com a libVLC 3 (carregada em tempo de execução).
//! O vídeo não vai para uma janela do VLC: cada quadro chega na memória
//! (callbacks "vmem") e o app desenha ele, o que permite o ambient light.

use std::ffi::{c_char, c_float, c_int, c_uint, c_void, CStr, CString};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use libloading::Library;

type Inst = c_void;
type Media = c_void;
type Mp = c_void;

#[repr(C)]
struct TrackDesc {
    id: c_int,
    name: *mut c_char,
    next: *mut TrackDesc,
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
}

macro_rules! sym {
    ($lib:expr, $name:literal) => {
        *$lib
            .get(concat!($name, "\0").as_bytes())
            .map_err(|e| format!("libVLC sem {}: {}", $name, e))?
    };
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
/// Maior largura entregue pelo VLC (vídeos maiores são reduzidos para poupar CPU)
const MAX_W: u32 = 1920;

pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// RGBA, linha a linha
    pub pixels: Vec<u8>,
    pub serial: u64,
    pub ambient: Vec<u8>,
    pub ambient_serial: u64,
}

/// Buffer onde o VLC escreve o quadro. Só o thread de vídeo do VLC mexe nele
/// (format -> lock -> unlock -> display), então não precisa de trava.
struct WriteBuf(std::cell::UnsafeCell<Vec<u8>>);
unsafe impl Sync for WriteBuf {}
unsafe impl Send for WriteBuf {}

struct Shared {
    write: WriteBuf,
    frame: Mutex<Frame>,
    dims: Mutex<(usize, usize)>,
    last_amb: Mutex<Instant>,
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
    let (mut w, mut h) = (*width, *height);
    if w == 0 || h == 0 {
        return 0;
    }
    if w > MAX_W {
        h = ((h as u64 * MAX_W as u64 / w as u64) as u32) & !1;
        w = MAX_W;
    }
    // "RGBA" = R, G, B, A em sequência
    std::ptr::copy_nonoverlapping(b"RGBA".as_ptr() as *const c_char, chroma, 4);
    *width = w;
    *height = h;
    *pitches = w * 4;
    *lines = h;
    let size = (w * h * 4) as usize;
    *shared.write.0.get() = vec![255u8; size];
    *shared.dims.lock().unwrap() = (w as usize, h as usize);
    1
}

unsafe extern "C" fn cb_cleanup(_opaque: *mut c_void) {}

unsafe extern "C" fn cb_lock(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    let shared = &*(opaque as *const Shared);
    let buf = &mut *shared.write.0.get();
    *planes = buf.as_mut_ptr() as *mut c_void;
    std::ptr::null_mut()
}

unsafe extern "C" fn cb_unlock(_opaque: *mut c_void, _pic: *mut c_void, _planes: *const *mut c_void) {}

unsafe extern "C" fn cb_display(opaque: *mut c_void, _pic: *mut c_void) {
    let shared = &*(opaque as *const Shared);
    let (w, h) = *shared.dims.lock().unwrap();
    let src = &*shared.write.0.get();
    if src.len() < w * h * 4 {
        return;
    }
    let mut f = shared.frame.lock().unwrap();
    f.width = w;
    f.height = h;
    f.pixels.clear();
    f.pixels.extend_from_slice(&src[..w * h * 4]);
    f.serial += 1;
    let mut last = shared.last_amb.lock().unwrap();
    if last.elapsed().as_millis() >= 120 {
        *last = Instant::now();
        f.ambient = downscale(src, w, h);
        f.ambient_serial += 1;
    }
    drop(last);
    drop(f);
    (shared.on_frame)();
}

/// Média de blocos: reduz o quadro para AMB_W x AMB_H
fn downscale(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; AMB_W * AMB_H * 4];
    for by in 0..AMB_H {
        let y0 = by * h / AMB_H;
        let y1 = ((by + 1) * h / AMB_H).max(y0 + 1);
        for bx in 0..AMB_W {
            let x0 = bx * w / AMB_W;
            let x1 = ((bx + 1) * w / AMB_W).max(x0 + 1);
            let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
            // amostra 1 a cada 4 pixels em cada direção (rápido e suficiente)
            let mut y = y0;
            while y < y1 {
                let row = y * w * 4;
                let mut x = x0;
                while x < x1 {
                    let i = row + x * 4;
                    r += src[i] as u64;
                    g += src[i + 1] as u64;
                    b += src[i + 2] as u64;
                    n += 1;
                    x += 4;
                }
                y += 4;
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
    pub fn new(on_frame: impl Fn() + Send + Sync + 'static) -> Result<Player, String> {
        let api = Arc::new(Api::load()?);
        let args: Vec<CString> = [
            "--no-video-title-show",
            "--no-snapshot-preview",
            "--no-stats",
            "--quiet",
            "--sub-language=por,pt,pob,pt-BR,eng,en",
            "--network-caching=1500",
            "--file-caching=600",
            "--avcodec-hw=any",
        ]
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
                write: WriteBuf(std::cell::UnsafeCell::new(Vec::new())),
                frame: Mutex::new(Frame {
                    width: 0,
                    height: 0,
                    pixels: Vec::new(),
                    serial: 0,
                    ambient: vec![0; AMB_W * AMB_H * 4],
                    ambient_serial: 0,
                }),
                dims: Mutex::new((0, 0)),
                last_amb: Mutex::new(Instant::now()),
                on_frame: Box::new(on_frame),
            }));
            (api.set_format_callbacks)(mp, Some(cb_format), Some(cb_cleanup));
            (api.set_callbacks)(mp, Some(cb_lock), Some(cb_unlock), Some(cb_display), shared as *mut c_void);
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

    pub fn frame(&self) -> std::sync::MutexGuard<'_, Frame> {
        unsafe { (*self.shared).frame.lock().unwrap() }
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
    /// 0..=150
    pub fn set_volume(&self, v: i32) {
        unsafe { (self.api.audio_set_volume)(self.mp, v.clamp(0, 150)) };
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
