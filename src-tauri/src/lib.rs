pub mod media;
pub mod mkv;
pub mod qbt_host;
mod assoc;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Cliente HTTP que conversa com a WebUI do qBittorrent.
/// Fica no Rust para guardar o cookie de sessão (SID) e mandar
/// Referer/Origin corretos, senão a proteção CSRF do qBittorrent recusa.
pub(crate) struct Qbt {
    pub(crate) base: Mutex<String>,
    pub(crate) client: Mutex<reqwest::Client>,
}

struct AppFlags {
    close_to_tray: AtomicBool,
    /// o Correnteza abriu o qBittorrent escondido e deve fechar ele junto
    managed_qbt: AtomicBool,
    pending_args: Mutex<Vec<String>>,
}

fn new_client() -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .expect("cliente http")
}

#[derive(Serialize)]
struct QbtResponse {
    status: u16,
    body: String,
}

#[tauri::command]
fn qbt_connect(state: State<'_, Qbt>, base_url: String) {
    let base = base_url.trim().trim_end_matches('/').to_string();
    *state.base.lock().unwrap() = base;
    *state.client.lock().unwrap() = new_client();
}

#[tauri::command]
async fn qbt_request(
    state: State<'_, Qbt>,
    method: String,
    path: String,
    params: Vec<(String, String)>,
    multipart: bool,
) -> Result<QbtResponse, String> {
    let base = state.base.lock().unwrap().clone();
    let client = state.client.lock().unwrap().clone();
    if base.is_empty() {
        return Err("Endereço do qBittorrent não configurado".into());
    }
    let url = format!("{}/api/v2/{}", base, path.trim_start_matches('/'));
    let req = if method.eq_ignore_ascii_case("GET") {
        client.get(&url).query(&params)
    } else if multipart {
        let mut form = reqwest::multipart::Form::new();
        for (k, v) in params {
            form = form.text(k, v);
        }
        client.post(&url).multipart(form)
    } else {
        client.post(&url).form(&params)
    };
    let resp = req
        .header("Referer", &base)
        .header("Origin", &base)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    Ok(QbtResponse { status, body })
}

/// Envia arquivos .torrent do disco para o qBittorrent.
#[tauri::command]
async fn qbt_add_files(
    state: State<'_, Qbt>,
    paths: Vec<String>,
    fields: Vec<(String, String)>,
) -> Result<QbtResponse, String> {
    let base = state.base.lock().unwrap().clone();
    let client = state.client.lock().unwrap().clone();
    let mut form = reqwest::multipart::Form::new();
    for (k, v) in fields {
        form = form.text(k, v);
    }
    for p in paths {
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {}", p, e))?;
        let name = Path::new(&p)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "arquivo.torrent".into());
        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(name)
            .mime_str("application/x-bittorrent")
            .map_err(|e| e.to_string())?;
        form = form.part("torrents", part);
    }
    let resp = client
        .post(format!("{}/api/v2/torrents/add", base))
        .header("Referer", &base)
        .header("Origin", &base)
        .multipart(form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    Ok(QbtResponse { status, body })
}

/// Abre o qBittorrent sem janela. Devolve a porta da interface web.
#[tauri::command]
fn qbt_start_hidden(flags: State<'_, AppFlags>, exe: String, port: u16) -> Result<u16, String> {
    let port = qbt_host::prepare_hidden(&exe, port)?;
    qbt_host::launch(&exe)?;
    qbt_host::hide_for(45);
    flags.managed_qbt.store(true, Ordering::Relaxed);
    Ok(port)
}

/// qBittorrent já estava aberto: esconde a janela dele agora
#[tauri::command]
fn qbt_hide_now(flags: State<'_, AppFlags>) -> usize {
    flags.managed_qbt.store(true, Ordering::Relaxed);
    qbt_host::hide_for(8);
    qbt_host::hide_main_windows()
}

#[tauri::command]
fn qbt_set_managed(flags: State<'_, AppFlags>, value: bool) {
    flags.managed_qbt.store(value, Ordering::Relaxed);
}

/// Desliga o modo escondido: devolve as opções de janela de antes
#[tauri::command]
fn qbt_restore_window(exe: String) -> Result<(), String> {
    qbt_host::restore_window_options(&exe)
}

/// Pede para o qBittorrent fechar (pela interface web)
async fn shutdown_qbt(app: &AppHandle) {
    let qbt = app.state::<Qbt>();
    let base = qbt.base.lock().unwrap().clone();
    let client = qbt.client.lock().unwrap().clone();
    if base.is_empty() {
        return;
    }
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(4),
        client
            .post(format!("{}/api/v2/app/shutdown", base))
            .header("Referer", &base)
            .header("Origin", &base)
            .send(),
    )
    .await;
}

#[tauri::command]
fn launch_qbittorrent(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("Não achei o qBittorrent em {}", path));
    }
    Command::new(&path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Tenta cada combinação pasta + nome (inclusive com a extensão .!qB
/// que o qBittorrent usa em arquivos incompletos) e devolve a que existe.
#[tauri::command]
fn resolve_file(dirs: Vec<String>, rel: String) -> Option<String> {
    for d in dirs.iter().filter(|d| !d.is_empty()) {
        let base = PathBuf::from(d);
        let mut p = base.clone();
        for part in rel.split(['/', '\\']) {
            p.push(part);
        }
        if p.exists() {
            return Some(p.to_string_lossy().to_string());
        }
        let incomplete = PathBuf::from(format!("{}.!qB", p.to_string_lossy()));
        if incomplete.exists() {
            return Some(incomplete.to_string_lossy().to_string());
        }
    }
    None
}

#[tauri::command]
fn open_player(
    player: String,
    file: String,
    title: String,
    start: Option<u64>,
) -> Result<(), String> {
    let player = if player.trim().is_empty() {
        which("mpv").unwrap_or_default()
    } else {
        player
    };
    if player.is_empty() {
        // Sem MPV: abre no player padrão do sistema
        return open_default(&file);
    }
    let mut cmd = Command::new(&player);
    let is_mpv = Path::new(&player)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase().contains("mpv"))
        .unwrap_or(false);
    if is_mpv {
        cmd.arg("--force-seekable=yes")
            .arg("--cache=yes")
            .arg(format!("--force-media-title={}", title));
        if let Some(s) = start.filter(|s| *s > 0) {
            cmd.arg(format!("--start={}", s));
        }
    }
    cmd.arg(&file).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn open_default(file: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", file])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(file)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Link inválido".into());
    }
    #[cfg(windows)]
    {
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        let p = path.replace('/', "\\");
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", p))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        let p = Path::new(&path);
        let dir = if p.is_dir() {
            p
        } else {
            p.parent().unwrap_or(p)
        };
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn which(bin: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<&str> = if cfg!(windows) {
        vec![".exe", ""]
    } else {
        vec![""]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let c = dir.join(format!("{}{}", bin, ext));
            if c.is_file() {
                return Some(c.to_string_lossy().to_string());
            }
        }
    }
    None
}

#[derive(Serialize)]
struct Defaults {
    qbittorrent: Option<String>,
    player: Option<String>,
    lampiao: Option<String>,
}

/// Abre um programa com argumentos (usado para o Lampião)
#[tauri::command]
fn launch_app(exe: String, args: Vec<String>) -> Result<(), String> {
    if !Path::new(&exe).exists() {
        return Err(format!("Não achei {}", exe));
    }
    Command::new(&exe).args(args).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn find_lampiao() -> Option<String> {
    if cfg!(windows) {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        for c in [
            format!("{}\\Programs\\Lampiao\\lampiao.exe", local),
            format!("{}\\Lampiao\\lampiao.exe", pf),
        ] {
            if Path::new(&c).exists() {
                return Some(c);
            }
        }
        None
    } else {
        which("lampiao")
    }
}

#[tauri::command]
fn find_defaults() -> Defaults {
    let mut qbt = None;
    let mut player = which("mpv");
    if cfg!(windows) {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        let pf86 =
            std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
        for c in [
            format!("{}\\qBittorrent\\qbittorrent.exe", pf),
            format!("{}\\qBittorrent\\qbittorrent.exe", pf86),
        ] {
            if Path::new(&c).exists() {
                qbt = Some(c);
                break;
            }
        }
        if player.is_none() {
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            for c in [
                format!("{}\\mpv\\mpv.exe", pf),
                format!("{}\\Programs\\mpv\\mpv.exe", local),
                format!("{}\\scoop\\apps\\mpv\\current\\mpv.exe", home),
                format!("{}\\mpv.net\\mpvnet.exe", pf),
            ] {
                if Path::new(&c).exists() {
                    player = Some(c);
                    break;
                }
            }
        }
    } else {
        qbt = which("qbittorrent").or_else(|| which("qbittorrent-nox"));
    }
    Defaults {
        qbittorrent: qbt,
        player,
        lampiao: find_lampiao(),
    }
}

#[tauri::command]
fn set_close_to_tray(flags: State<'_, AppFlags>, value: bool) {
    flags.close_to_tray.store(value, Ordering::Relaxed);
}

#[tauri::command]
fn take_pending_args(flags: State<'_, AppFlags>) -> Vec<String> {
    std::mem::take(&mut *flags.pending_args.lock().unwrap())
}

#[tauri::command]
fn set_tray_tooltip(app: AppHandle, text: String) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(text));
    }
}

/// Argumentos que interessam: links magnet e caminhos de .torrent
fn torrent_args(args: &[String]) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| a.starts_with("magnet:") || a.to_lowercase().ends_with(".torrent"))
        .cloned()
        .collect()
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn run() {
    let initial: Vec<String> = std::env::args().collect();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            show_main(app);
            let found = torrent_args(&argv);
            if !found.is_empty() {
                let _ = app.emit("open-args", found);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Qbt {
            base: Mutex::new(String::new()),
            client: Mutex::new(new_client()),
        })
        .manage(AppFlags {
            close_to_tray: AtomicBool::new(true),
            managed_qbt: AtomicBool::new(false),
            pending_args: Mutex::new(torrent_args(&initial)),
        })
        .setup(|app| {
            let media = media::start(0, media::qbt_fetcher(app.handle()));
            app.manage(media);
            let show = MenuItem::with_id(app, "show", "Abrir Correnteza", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause_all", "Pausar tudo", true, None::<&str>)?;
            let resume = MenuItem::with_id(app, "resume_all", "Retomar tudo", true, None::<&str>)?;
            let alt = MenuItem::with_id(
                app,
                "alt_speed",
                "Alternar limite de velocidade",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &pause, &resume, &alt, &sep, &quit])?;

            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Correnteza")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if app.state::<AppFlags>().managed_qbt.load(Ordering::Relaxed) {
                                shutdown_qbt(&app).await;
                            }
                            app.exit(0);
                        });
                    }
                    other => {
                        let _ = app.emit("tray-action", other.to_string());
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let flags = window.state::<AppFlags>();
                if flags.close_to_tray.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            qbt_connect,
            qbt_request,
            qbt_add_files,
            launch_qbittorrent,
            resolve_file,
            open_player,
            reveal_path,
            open_url,
            launch_app,
            qbt_start_hidden,
            qbt_hide_now,
            qbt_set_managed,
            qbt_restore_window,
            assoc::assoc_status,
            assoc::assoc_register,
            assoc::assoc_open_settings,
            find_defaults,
            set_close_to_tray,
            take_pending_args,
            set_tray_tooltip,
            media::media_open,
            media::media_close,
            media::media_probe
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Correnteza");
}
