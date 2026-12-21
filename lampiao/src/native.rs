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
