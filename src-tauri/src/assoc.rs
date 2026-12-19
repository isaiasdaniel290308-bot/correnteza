//! Faz o Windows abrir links magnet e arquivos .torrent no Correnteza.
//! Grava as chaves no registro do usuário (sem precisar de administrador)
//! e registra o app em "Aplicativos padrão" do Windows.

use serde::Serialize;

#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "correnteza" | "outro" | "nenhum"
    pub magnet: String,
    pub torrent: String,
    /// nome de quem abre hoje, quando é outro programa
    pub magnet_owner: String,
    pub torrent_owner: String,
    pub supported: bool,
}

#[cfg(windows)]
mod imp {
    use super::Status;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const PROG_TORRENT: &str = "Correnteza.Torrent";
    const PROG_MAGNET: &str = "Correnteza.Magnet";

    fn exe() -> Result<String, String> {
        std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .map_err(|e| e.to_string())
    }

    fn set(path: &str, name: &str, value: &str) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(path).map_err(|e| format!("{}: {}", path, e))?;
        key.set_value(name, &value.to_string()).map_err(|e| format!("{}: {}", path, e))
    }

    fn get(path: &str, name: &str) -> Option<String> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(path)
            .ok()?
            .get_value::<String, _>(name)
            .ok()
    }

    pub fn register() -> Result<(), String> {
        let exe = exe()?;
        let cmd = format!("\"{}\" \"%1\"", exe);
        let icon = format!("\"{}\",0", exe);

        // tipo "arquivo torrent" do Correnteza
        let t = format!("Software\\Classes\\{}", PROG_TORRENT);
        set(&t, "", "Arquivo torrent")?;
        set(&format!("{}\\DefaultIcon", t), "", &icon)?;
        set(&format!("{}\\shell\\open\\command", t), "", &cmd)?;
        set("Software\\Classes\\.torrent", "", PROG_TORRENT)?;
        set("Software\\Classes\\.torrent\\OpenWithProgids", PROG_TORRENT, "")?;

        // link magnet (o protocolo e um tipo próprio para a tela de apps padrão)
        for key in ["Software\\Classes\\magnet".to_string(), format!("Software\\Classes\\{}", PROG_MAGNET)] {
            set(&key, "", "URL:Link magnet")?;
            set(&key, "URL Protocol", "")?;
            set(&format!("{}\\DefaultIcon", key), "", &icon)?;
            set(&format!("{}\\shell\\open\\command", key), "", &cmd)?;
        }

        // aparece em Configurações > Aplicativos padrão
        let cap = "Software\\Correnteza\\Capabilities";
        set(cap, "ApplicationName", "Correnteza")?;
        set(cap, "ApplicationDescription", "Downloads de torrent com uma interface organizada")?;
        set(&format!("{}\\FileAssociations", cap), ".torrent", PROG_TORRENT)?;
        set(&format!("{}\\URLAssociations", cap), "magnet", PROG_MAGNET)?;
        set("Software\\RegisteredApplications", "Correnteza", cap)?;

        notify_shell();
        Ok(())
    }

    /// Quem o Windows usa hoje. A escolha do usuário (UserChoice) vence tudo
    /// e só pode ser trocada por ele, nas configurações do Windows.
    pub fn status() -> Status {
        let magnet_choice = get(
            "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\magnet\\UserChoice",
            "ProgId",
        );
        let torrent_choice = get(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.torrent\\UserChoice",
            "ProgId",
        );
        let me = exe().unwrap_or_default().to_lowercase();
        let magnet_cmd = get("Software\\Classes\\magnet\\shell\\open\\command", "").unwrap_or_default();
        let torrent_cls = get("Software\\Classes\\.torrent", "").unwrap_or_default();

        let judge = |choice: &Option<String>, fallback_ours: bool, fallback_any: bool| -> (String, String) {
            match choice {
                Some(c) if c.starts_with("Correnteza") => ("correnteza".into(), String::new()),
                Some(c) => ("outro".into(), friendly(c)),
                None if fallback_ours => ("correnteza".into(), String::new()),
                None if fallback_any => ("outro".into(), String::new()),
                None => ("nenhum".into(), String::new()),
            }
        };
        let (magnet, magnet_owner) = judge(
            &magnet_choice,
            !me.is_empty() && magnet_cmd.to_lowercase().contains(&me),
            !magnet_cmd.is_empty(),
        );
        let (torrent, torrent_owner) = judge(&torrent_choice, torrent_cls == PROG_TORRENT, !torrent_cls.is_empty());
        Status {
            magnet,
            torrent,
            magnet_owner,
            torrent_owner,
            supported: true,
        }
    }

    fn friendly(progid: &str) -> String {
        let p = progid.to_lowercase();
        if p.contains("qbittorrent") {
            "qBittorrent".into()
        } else if p.contains("utorrent") {
            "uTorrent".into()
        } else if p.contains("bittorrent") {
            "BitTorrent".into()
        } else if p.contains("chrome") {
            "Chrome".into()
        } else if p.contains("msedge") {
            "Edge".into()
        } else {
            progid.split('.').next().unwrap_or(progid).to_string()
        }
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, a: *const std::ffi::c_void, b: *const std::ffi::c_void);
    }

    fn notify_shell() {
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) }
    }

    /// Abre a página do Correnteza em Aplicativos padrão (Windows 11) ou a lista geral
    pub fn open_default_apps() {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:defaultapps?registeredAppUser=Correnteza"])
            .creation_flags(0x0800_0000)
            .spawn();
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Status;
    pub fn register() -> Result<(), String> {
        Err("Só funciona no Windows".into())
    }
    pub fn status() -> Status {
        Status::default()
    }
    pub fn open_default_apps() {}
}

#[tauri::command]
pub fn assoc_status() -> Status {
    imp::status()
}

#[tauri::command]
pub fn assoc_register() -> Result<Status, String> {
    imp::register()?;
    Ok(imp::status())
}

#[tauri::command]
pub fn assoc_open_settings() {
    imp::open_default_apps()
}
