//! "qBittorrent escondido": o Correnteza abre o qBittorrent sem janela nem
//! ícone na bandeja, e fecha ele junto. Para isso ajusta o arquivo de
//! configuração do qBittorrent antes de abrir (só quando ele está fechado,
//! porque ele regrava o arquivo ao sair) e esconde a janela principal.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Onde fica o qBittorrent.ini que esse qBittorrent usa
pub fn config_path(exe: &str) -> Option<PathBuf> {
    // versão portátil: perfil ao lado do .exe
    if let Some(dir) = Path::new(exe).parent() {
        let portable = dir.join("profile").join("qBittorrent").join("config").join("qBittorrent.ini");
        if portable.parent().map(|p| p.exists()).unwrap_or(false) {
            return Some(portable);
        }
    }
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("qBittorrent").join("qBittorrent.ini"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|c| c.join("qBittorrent").join("qBittorrent.conf"))
    }
}

/// Editor simples de .ini no formato do Qt ([Seção] e chave=valor)
pub struct Ini {
    lines: Vec<String>,
}

impl Ini {
    pub fn parse(text: &str) -> Ini {
        Ini {
            lines: text.replace("\r\n", "\n").lines().map(String::from).collect(),
        }
    }

    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        let mut cur = String::new();
        for l in &self.lines {
            let t = l.trim();
            if t.starts_with('[') && t.ends_with(']') {
                cur = t[1..t.len() - 1].to_string();
            } else if cur == section {
                if let Some((k, v)) = t.split_once('=') {
                    if k.trim() == key {
                        return Some(v.to_string());
                    }
                }
            }
        }
        None
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let mut cur = String::new();
        let mut section_end: Option<usize> = None;
        for i in 0..self.lines.len() {
            let t = self.lines[i].trim().to_string();
            if t.starts_with('[') && t.ends_with(']') {
                cur = t[1..t.len() - 1].to_string();
                continue;
            }
            if cur == section {
                section_end = Some(i);
                if let Some((k, _)) = t.split_once('=') {
                    if k.trim() == key {
                        self.lines[i] = format!("{}={}", key, value);
                        return;
                    }
                }
            }
        }
        let header = format!("[{}]", section);
        match section_end {
            Some(i) => self.lines.insert(i + 1, format!("{}={}", key, value)),
            None => {
                // seção vazia já existe? coloca logo depois do cabeçalho
                if let Some(h) = self.lines.iter().position(|l| l.trim() == header) {
                    self.lines.insert(h + 1, format!("{}={}", key, value));
                } else {
                    if self.lines.last().map(|l| !l.trim().is_empty()).unwrap_or(false) {
                        self.lines.push(String::new());
                    }
                    self.lines.push(header);
                    self.lines.push(format!("{}={}", key, value));
                }
            }
        }
    }

    pub fn text(&self) -> String {
        let nl = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut s = self.lines.join(nl);
        s.push_str(nl);
        s
    }
}

/// As opções que deixam o qBittorrent invisível e com a interface web ligada.
/// Escreve os nomes antigos (4.x) e novos (5.x); o que não for reconhecido é ignorado.
const HIDDEN_KEYS: &[(&str, &str, &str)] = &[
    ("LegalNotice", "Accepted", "true"),
    ("Preferences", "General\\SystrayEnabled", "false"),
    ("Preferences", "General\\SystemTrayEnabled", "false"),
    ("Preferences", "General\\StartMinimized", "true"),
    ("GUI", "StartUpWindowState", "Minimized"),
    ("Preferences", "General\\NoSplashScreen", "true"),
    ("Preferences", "General\\ExitConfirm", "false"),
    ("Preferences", "Advanced\\updateCheck", "false"),
    ("Preferences", "Win32\\NeverCheckFileAssocation", "true"),
    ("Preferences", "Advanced\\neverCheckFileAssocation", "true"),
];

/// Opções de janela que guardamos para devolver se o usuário desligar o modo escondido
const GUI_KEYS: &[(&str, &str)] = &[
    ("Preferences", "General\\SystrayEnabled"),
    ("Preferences", "General\\SystemTrayEnabled"),
    ("Preferences", "General\\StartMinimized"),
    ("GUI", "StartUpWindowState"),
    ("Preferences", "General\\NoSplashScreen"),
];

/// Prepara o .ini e devolve a porta em que a interface web vai ficar
/// (a que já estava configurada, se houver; senão `port`).
pub fn prepare_hidden(exe: &str, port: u16) -> Result<u16, String> {
    let path = config_path(exe).ok_or("Não achei a pasta de configuração do qBittorrent")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let original = std::fs::read_to_string(&path).unwrap_or_default();
    // cópia de segurança, só da primeira vez
    let backup = path.with_extension("ini.antes-do-correnteza");
    if !backup.exists() && !original.is_empty() {
        let _ = std::fs::write(&backup, &original);
    }
    let mut ini = Ini::parse(&original);
    for (sec, key, val) in HIDDEN_KEYS {
        ini.set(sec, key, val);
    }
    let existing = ini
        .get("WebUI", "Port")
        .or_else(|| ini.get("Preferences", "WebUI\\Port"))
        .and_then(|p| p.trim().parse::<u16>().ok());
    let final_port = existing.unwrap_or(port);
    let p = final_port.to_string();
    for (sec, prefix) in [("Preferences", "WebUI\\"), ("WebUI", "")] {
        ini.set(sec, &format!("{}Enabled", prefix), "true");
        ini.set(sec, &format!("{}LocalHostAuth", prefix), "false");
        ini.set(sec, &format!("{}Port", prefix), &p);
    }
    std::fs::write(&path, ini.text()).map_err(|e| e.to_string())?;
    Ok(final_port)
}

/// Devolve as opções de janela de antes (o qBittorrent precisa estar fechado)
pub fn restore_window_options(exe: &str) -> Result<(), String> {
    let path = config_path(exe).ok_or("Não achei a configuração do qBittorrent")?;
    let backup = path.with_extension("ini.antes-do-correnteza");
    let before = Ini::parse(&std::fs::read_to_string(&backup).unwrap_or_default());
    let mut ini = Ini::parse(&std::fs::read_to_string(&path).unwrap_or_default());
    for (sec, key) in GUI_KEYS {
        let default = match *key {
            "General\\StartMinimized" => "false",
            "StartUpWindowState" => "Normal",
            _ => "true",
        };
        let v = before.get(sec, key).unwrap_or_else(|| default.to_string());
        ini.set(sec, key, &v);
    }
    std::fs::write(&path, ini.text()).map_err(|e| e.to_string())
}

pub fn launch(exe: &str) -> Result<u32, String> {
    if !Path::new(exe).exists() {
        return Err(format!("Não achei o qBittorrent em {}", exe));
    }
    let child = Command::new(exe).spawn().map_err(|e| e.to_string())?;
    Ok(child.id())
}

// ---------------- esconder a janela (Windows) ----------------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    type Hwnd = *mut c_void;
    type Bool = i32;
    type EnumProc = unsafe extern "system" fn(Hwnd, isize) -> Bool;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: EnumProc, lparam: isize) -> Bool;
        fn IsWindowVisible(hwnd: Hwnd) -> Bool;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> Bool;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: Bool, pid: u32) -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> Bool;
        fn QueryFullProcessImageNameW(h: *mut c_void, flags: u32, buf: *mut u16, size: *mut u32) -> Bool;
    }

    const SW_HIDE: i32 = 0;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    fn is_qbt_process(pid: u32) -> bool {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0;
            CloseHandle(h);
            ok && String::from_utf16_lossy(&buf[..size as usize])
                .to_lowercase()
                .ends_with("qbittorrent.exe")
        }
    }

    unsafe extern "system" fn each(hwnd: Hwnd, lparam: isize) -> Bool {
        let count = &mut *(lparam as *mut usize);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        // só a janela principal ("qBittorrent v5.0.2" ou "[D: …] qBittorrent v…");
        // diálogos que pedem resposta continuam aparecendo
        if !title.contains("qBittorrent v") {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if is_qbt_process(pid) {
            ShowWindow(hwnd, SW_HIDE);
            *count += 1;
        }
        1
    }

    pub fn hide_main_windows() -> usize {
        let mut count = 0usize;
        unsafe {
            EnumWindows(each, &mut count as *mut usize as isize);
        }
        count
    }
}

/// Esconde a janela principal do qBittorrent. Devolve quantas escondeu.
pub fn hide_main_windows() -> usize {
    #[cfg(windows)]
    {
        win::hide_main_windows()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Fica escondendo a janela por um tempo depois de abrir (ela aparece com atraso)
pub fn hide_for(seconds: u64) {
    std::thread::spawn(move || {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while std::time::Instant::now() < end {
            hide_main_windows();
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_set_and_get() {
        let mut ini = Ini::parse("[LegalNotice]\nAccepted=false\n\n[Preferences]\nWebUI\\Port=9090\nGeneral\\Locale=pt_BR\n");
        ini.set("Preferences", "WebUI\\Port", "8080");
        ini.set("Preferences", "General\\SystrayEnabled", "false");
        ini.set("GUI", "StartUpWindowState", "Minimized");
        ini.set("LegalNotice", "Accepted", "true");
        assert_eq!(ini.get("Preferences", "WebUI\\Port").as_deref(), Some("8080"));
        assert_eq!(ini.get("Preferences", "General\\Locale").as_deref(), Some("pt_BR"));
        assert_eq!(ini.get("GUI", "StartUpWindowState").as_deref(), Some("Minimized"));
        assert_eq!(ini.get("LegalNotice", "Accepted").as_deref(), Some("true"));
        let t = ini.text();
        assert_eq!(t.matches("[Preferences]").count(), 1);
        assert_eq!(t.matches("WebUI\\Port").count(), 1);
    }
}
