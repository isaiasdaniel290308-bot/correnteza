//! Janela filha onde o próprio VLC desenha o vídeo (como no VLC normal).
//! Windows: janela STATIC filha (transparente para o mouse). Linux: janela X11 filha.

#![allow(unsafe_op_in_unsafe_fn)]

use raw_window_handle::RawWindowHandle;

pub struct VideoWindow {
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(target_os = "linux")]
    x: Option<x11::X>,
    shown: bool,
    rect: (i32, i32, i32, i32),
    radius: i32,
    clip: (i32, i32, i32, i32),
    holes: Vec<(i32, i32, i32, i32)>,
}

impl VideoWindow {
    /// Cria a janela filha dentro da janela do app
    pub fn new(parent: RawWindowHandle) -> Result<VideoWindow, String> {
        #[cfg(windows)]
        {
            let RawWindowHandle::Win32(h) = parent else {
                return Err("janela sem HWND".into());
            };
            let hwnd = unsafe { win::create_child(h.hwnd.get()) }?;
            Ok(VideoWindow { hwnd, shown: true, rect: (0, 0, 0, 0), radius: -1, clip: (0, 0, 0, 0), holes: Vec::new() })
        }
        #[cfg(target_os = "linux")]
        {
            let parent_id = match parent {
                RawWindowHandle::Xlib(h) => h.window as u64,
                RawWindowHandle::Xcb(h) => h.window.get() as u64,
                _ => return Err("janela sem X11".into()),
            };
            let x = unsafe { x11::X::create_child(parent_id) }?;
            Ok(VideoWindow { x: Some(x), shown: true, rect: (0, 0, 0, 0), radius: -1, clip: (0, 0, 0, 0), holes: Vec::new() })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = parent;
            Err("sem suporte nesta plataforma".into())
        }
    }

    /// Identificador para passar ao VLC (HWND ou XID)
    pub fn handle(&self) -> u64 {
        #[cfg(windows)]
        {
            self.hwnd as u64
        }
        #[cfg(target_os = "linux")]
        {
            self.x.as_ref().map(|x| x.win).unwrap_or(0)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            0
        }
    }

    /// Posição e tamanho em pixels físicos, relativos à área interna da janela.
    /// `holes` (relativos à própria janela do vídeo) ficam vazados para os controles
    /// do app aparecerem por cima.
    /// `clip` (relativo à janela do vídeo) é a parte que aparece: as faixas pretas do arquivo ficam de fora.
    pub fn place(&mut self, x: i32, y: i32, w: i32, h: i32, clip: (i32, i32, i32, i32), radius: i32, holes: &[(i32, i32, i32, i32)]) {
        let r = (x, y, w.max(1), h.max(1));
        if r == self.rect && radius == self.radius && clip == self.clip && holes == self.holes.as_slice() {
            return;
        }
        let moved = r != self.rect;
        self.rect = r;
        self.radius = radius;
        self.clip = clip;
        self.holes = holes.to_vec();
        #[cfg(windows)]
        unsafe {
            if moved {
                win::move_window(self.hwnd, r.0, r.1, r.2, r.3);
            }
            win::shape(self.hwnd, clip, radius, holes);
        }
        #[cfg(not(windows))]
        let _ = moved;
        #[cfg(target_os = "linux")]
        if let Some(xw) = &self.x {
            unsafe { xw.move_resize(r.0, r.1, r.2 as u32, r.3 as u32) };
        }
    }

    pub fn show(&mut self, on: bool) {
        if on == self.shown {
            return;
        }
        self.shown = on;
        #[cfg(windows)]
        unsafe {
            win::show(self.hwnd, on);
        }
        #[cfg(target_os = "linux")]
        if let Some(xw) = &self.x {
            unsafe { xw.show(on) };
        }
    }
}

/// Botão esquerdo apertado agora (Windows). None = use os eventos normais.
pub fn left_down() -> Option<bool> {
    #[cfg(windows)]
    unsafe {
        return Some(win::left_down());
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Miniatura RGBA (largura `tw`) de um pedaço da tela, em pixels físicos.
/// Usada para o ambient light sem pedir nada ao VLC (as fotos do VLC fazem a legenda piscar).
pub fn capture(rect: (i32, i32, i32, i32), tw: i32) -> Option<(Vec<u8>, usize, usize)> {
    #[cfg(windows)]
    unsafe {
        return win::capture(rect, tw);
    }
    #[cfg(not(windows))]
    {
        let _ = (rect, tw);
        None
    }
}

/// Posição do cursor na tela (o mouse em cima do vídeo não chega no egui)
pub fn cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        return win::cursor();
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            inst: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn MoveWindow(hwnd: *mut c_void, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn SetWindowRgn(hwnd: *mut c_void, rgn: *mut c_void, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> *mut c_void;
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> *mut c_void;
        fn CombineRgn(dst: *mut c_void, a: *mut c_void, b: *mut c_void, mode: i32) -> i32;
        fn DeleteObject(o: *mut c_void) -> i32;
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        xppm: i32,
        yppm: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, dc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(dc: *mut c_void, w: i32, h: i32) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
        fn DeleteDC(dc: *mut c_void) -> i32;
        fn SetStretchBltMode(dc: *mut c_void, mode: i32) -> i32;
        fn SetBrushOrgEx(dc: *mut c_void, x: i32, y: i32, old: *mut c_void) -> i32;
        fn StretchBlt(dst: *mut c_void, x: i32, y: i32, w: i32, h: i32, src: *mut c_void, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> i32;
        fn GetDIBits(dc: *mut c_void, bmp: *mut c_void, start: u32, lines: u32, bits: *mut c_void, bi: *mut BitmapInfoHeader, usage: u32) -> i32;
    }

    pub unsafe fn capture(rect: (i32, i32, i32, i32), tw: i32) -> Option<(Vec<u8>, usize, usize)> {
        let (x, y, w, h) = rect;
        if w < 8 || h < 8 {
            return None;
        }
        let th = ((h as i64 * tw as i64) / w as i64).clamp(4, 512) as i32;
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, tw, th);
        let old = SelectObject(mem, bmp);
        SetStretchBltMode(mem, 4); // HALFTONE: média dos pixels
        SetBrushOrgEx(mem, 0, 0, std::ptr::null_mut());
        let ok = StretchBlt(mem, 0, 0, tw, th, screen, x, y, w, h, 0x00CC_0020) != 0; // SRCCOPY
        let mut out = vec![0u8; (tw * th * 4) as usize];
        let mut bi = BitmapInfoHeader {
            size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            width: tw,
            height: -th, // de cima para baixo
            planes: 1,
            bit_count: 32,
            compression: 0,
            size_image: 0,
            xppm: 0,
            yppm: 0,
            clr_used: 0,
            clr_important: 0,
        };
        SelectObject(mem, old);
        let lines = if ok { GetDIBits(mem, bmp, 0, th as u32, out.as_mut_ptr() as *mut c_void, &mut bi, 0) } else { 0 };
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        if lines <= 0 {
            return None;
        }
        // BGRA -> RGBA
        for px in out.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        Some((out, tw as usize, th as usize))
    }

    /// Recorte da janela: cantos arredondados e buracos para os controles
    pub unsafe fn shape(h: isize, clip: (i32, i32, i32, i32), r: i32, holes: &[(i32, i32, i32, i32)]) {
        let (cx, cy, w, hh) = clip;
        let rgn = if r > 0 { CreateRoundRectRgn(cx, cy, cx + w + 1, cy + hh + 1, r * 2, r * 2) } else { CreateRectRgn(cx, cy, cx + w, cy + hh) };
        for &(x, y, hw, hh2) in holes {
            let hole = CreateRectRgn(x, y, x + hw, y + hh2);
            CombineRgn(rgn, rgn, hole, 4); // RGN_DIFF
            DeleteObject(hole);
        }
        // o Windows passa a ser dono da região: não precisa liberar
        SetWindowRgn(h as *mut c_void, rgn, 1);
    }

    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    // desativada: não rouba o foco do teclado e o mouse vai para a janela do app
    const WS_DISABLED: u32 = 0x0800_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// STATIC sem SS_NOTIFY é transparente para o mouse: cliques e movimento
    /// passam para a janela do app.
    pub unsafe fn create_child(parent: isize) -> Result<isize, String> {
        let class = wide("STATIC");
        let name = wide("Lampião vídeo");
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            name.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_DISABLED,
            0,
            0,
            16,
            16,
            parent as *mut c_void,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if h.is_null() {
            return Err("não consegui criar a janela do vídeo".into());
        }
        Ok(h as isize)
    }

    pub unsafe fn move_window(h: isize, x: i32, y: i32, w: i32, hh: i32) {
        MoveWindow(h as *mut c_void, x, y, w, hh, 1);
    }

    pub unsafe fn show(h: isize, on: bool) {
        ShowWindow(h as *mut c_void, if on { 5 } else { 0 });
    }

    pub unsafe fn left_down() -> bool {
        (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0
    }

    pub unsafe fn cursor() -> Option<(i32, i32)> {
        let mut p = Point { x: 0, y: 0 };
        if GetCursorPos(&mut p) != 0 {
            Some((p.x, p.y))
        } else {
            None
        }
    }
}

#[cfg(target_os = "linux")]
mod x11 {
    use x11_dl::xlib::{Display, Xlib};

    pub struct X {
        lib: Xlib,
        dpy: *mut Display,
        pub win: u64,
    }

    impl X {
        pub unsafe fn create_child(parent: u64) -> Result<X, String> {
            let lib = Xlib::open().map_err(|e| e.to_string())?;
            let dpy = (lib.XOpenDisplay)(std::ptr::null());
            if dpy.is_null() {
                return Err("sem display X".into());
            }
            let screen = (lib.XDefaultScreen)(dpy);
            let black = (lib.XBlackPixel)(dpy, screen);
            let win = (lib.XCreateSimpleWindow)(dpy, parent, 0, 0, 16, 16, 0, black, black);
            (lib.XMapWindow)(dpy, win);
            (lib.XFlush)(dpy);
            Ok(X { lib, dpy, win })
        }

        pub unsafe fn move_resize(&self, x: i32, y: i32, w: u32, h: u32) {
            (self.lib.XMoveResizeWindow)(self.dpy, self.win, x, y, w, h);
            (self.lib.XFlush)(self.dpy);
        }

        pub unsafe fn show(&self, on: bool) {
            if on {
                (self.lib.XMapWindow)(self.dpy, self.win);
            } else {
                (self.lib.XUnmapWindow)(self.dpy, self.win);
            }
            (self.lib.XFlush)(self.dpy);
        }
    }
}
