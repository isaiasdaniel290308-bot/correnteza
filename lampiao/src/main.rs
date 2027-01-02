// Lampião: player de vídeo baseado na libVLC, com ambient light.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ambient;
mod config;
mod gpu;
mod icons;
mod keys;
mod native;
mod panel;
mod vlc;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Id, Key, Mesh,
    Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};

use config::{AtEnd, Fill, LIGHT_PRESETS, Settings, Wheel};
use icons::Icon;
use vlc::{Player, State, AMB_H, AMB_W};

/// Cores que o usuário pode trocar nos ajustes (0xRRGGBB)
static BG_COLOR: AtomicU32 = AtomicU32::new(0x08080A);
static ACCENT_COLOR: AtomicU32 = AtomicU32::new(0xE8A33D);

fn from_u32(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}
fn bg() -> Color32 {
    from_u32(BG_COLOR.load(Ordering::Relaxed))
}
fn accent() -> Color32 {
    from_u32(ACCENT_COLOR.load(Ordering::Relaxed))
}
/// Destaque com o mouse em cima
fn accent_hot() -> Color32 {
    accent().lerp_to_gamma(Color32::WHITE, 0.15)
}
/// Texto em cima da cor de destaque
fn on_accent() -> Color32 {
    let c = accent();
    if 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32 > 120.0 { Color32::from_rgb(26, 18, 7) } else { Color32::WHITE }
}
const TEXT: Color32 = Color32::from_rgb(236, 233, 226);
const DIM: Color32 = Color32::from_rgb(160, 158, 150);
const FAINT: Color32 = Color32::from_rgb(105, 104, 98);
const PANEL: Color32 = Color32::from_rgb(26, 27, 31);

const VIDEO_EXT: &[&str] = &[
    "mkv", "mp4", "avi", "webm", "m4v", "mov", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg", "ogv", "3gp", "vob",
];
const AUDIO_EXT: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav"];
const SUB_EXT: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx"];

fn ext_of(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
struct Entry {
    target: String,
    title: String,
    key: String,
}

impl Entry {
    fn local(p: &Path) -> Entry {
        Entry {
            target: p.to_string_lossy().to_string(),
            title: p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            key: p.to_string_lossy().to_string(),
        }
    }
}

/// Comparação "natural": episódio 2 vem antes do 10
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().filter(|c| c.is_ascii_digit()) {
                    na.push(*c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().filter(|c| c.is_ascii_digit()) {
                    nb.push(*c);
                    bi.next();
                }
                let (va, vb) = (na.parse::<u128>().unwrap_or(0), nb.parse::<u128>().unwrap_or(0));
                if va != vb {
                    return va.cmp(&vb);
                }
            }
            (Some(x), Some(y)) => {
                let (lx, ly) = (x.to_lowercase().next(), y.to_lowercase().next());
                if lx != ly {
                    return lx.cmp(&ly);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Os outros vídeos da mesma pasta viram a lista de reprodução
fn folder_playlist(file: &Path) -> (Vec<Entry>, usize) {
    let mut files: Vec<PathBuf> = file
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && VIDEO_EXT.contains(&ext_of(&p.to_string_lossy()).as_str()))
                .collect()
        })
        .unwrap_or_default();
    if files.is_empty() {
        return (vec![Entry::local(file)], 0);
    }
    files.sort_by(|a, b| natural_cmp(&a.file_name().unwrap().to_string_lossy(), &b.file_name().unwrap().to_string_lossy()));
    let idx = files.iter().position(|p| p == file).unwrap_or(0);
    if !files.iter().any(|p| p == file) {
        files.insert(0, file.to_path_buf());
    }
    (files.iter().map(|p| Entry::local(p)).collect(), idx)
}

/// Caminho absoluto sem o prefixo \\?\ que o Windows às vezes põe
/// (o VLC não abre bem caminhos nesse formato)
fn clean_path(p: &str) -> PathBuf {
    let p = p.trim().trim_matches('"');
    let p = p.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{}", r)).unwrap_or_else(|| p.strip_prefix(r"\\?\").unwrap_or(p).to_string());
    let pb = PathBuf::from(p);
    std::path::absolute(&pb).unwrap_or(pb)
}

/// lampiao <arquivo|url> [--title T] [--key K] [<url2> --title T2 ...] [--index N] [--start SEG]
fn parse_args(args: Vec<String>) -> (Vec<Entry>, usize, i64) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut index = 0usize;
    let mut start = -1i64;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let next = args.get(i + 1).cloned().unwrap_or_default();
        match a.as_str() {
            "--title" => {
                if let Some(e) = entries.last_mut() {
                    e.title = next;
                }
                i += 1;
            }
            "--key" => {
                if let Some(e) = entries.last_mut() {
                    e.key = next;
                }
                i += 1;
            }
            "--index" => {
                index = next.parse().unwrap_or(0);
                i += 1;
            }
            "--start" => {
                start = next.parse::<f64>().map(|s| (s * 1000.0) as i64).unwrap_or(-1);
                i += 1;
            }
            _ if a.starts_with("--") => {}
            _ => {
                if a.contains("://") {
                    entries.push(Entry {
                        target: a.clone(),
                        title: a.rsplit('/').next().unwrap_or(a).to_string(),
                        key: a.clone(),
                    });
                } else {
                    entries.push(Entry::local(&clean_path(a)));
                }
            }
        }
        i += 1;
    }
    // um único arquivo local: a pasta inteira vira lista
    if entries.len() == 1 && !entries[0].target.contains("://") {
        let p = clean_path(&entries[0].target);
        let (list, idx) = folder_playlist(&p);
        return (list, idx, start);
    }
    (entries, index, start)
}

fn fmt_time(ms: i64) -> String {
    let t = (ms.max(0) / 1000) as u64;
    let (h, m, s) = (t / 3600, (t % 3600) / 60, t % 60);
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

/// Tira o "Track 1 - " que o VLC põe nos nomes
fn clean_track(name: &str) -> String {
    let n = name.trim();
    let n = n
        .strip_prefix("Track ")
        .or_else(|| n.strip_prefix("Faixa "))
        .and_then(|r| r.split_once(" - ").map(|(_, rest)| rest))
        .unwrap_or(n);
    let n = n.replace(['[', ']'], "");
    let map = [
        ("Japanese", "Japonês"),
        ("English", "Inglês"),
        ("Portuguese", "Português"),
        ("Brazilian Portuguese", "Português (BR)"),
        ("Spanish", "Espanhol"),
        ("French", "Francês"),
        ("German", "Alemão"),
        ("Italian", "Italiano"),
        ("Russian", "Russo"),
        ("Korean", "Coreano"),
        ("Chinese", "Chinês"),
        ("Arabic", "Árabe"),
        ("Disable", "Desligado"),
    ];
    let mut out = n.trim().to_string();
    for (a, b) in map {
        if out == a {
            return b.to_string();
        }
        out = out.replace(&format!(" - {}", a), &format!(" · {}", b));
        if out.ends_with(a) {
            out = format!("{}{}", &out[..out.len() - a.len()], b);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Subs,
    Audio,
    Speed,
    Ambient,
    List,
}

struct App {
    player: Option<Arc<Player>>,
    player_rx: Option<std::sync::mpsc::Receiver<Result<Player, String>>>,
    /// janela filha onde o VLC desenha (modo direto). None = modo compatível
    native: Option<native::VideoWindow>,
    /// miniatura para o ambient light no modo direto (rgba AMB_W x AMB_H, número da foto)
    snap: Arc<Mutex<Snap>>,
    /// corte aplicado no VLC agora (topo, base em pixels do arquivo)
    crop_px: (u32, u32),
    /// tamanho original do arquivo (o VLC passa a informar o tamanho cortado depois do corte)
    src_size: Option<(u32, u32)>,
    snap_on: Arc<AtomicBool>,
    /// áreas do app desenhadas por cima do vídeo neste quadro
    chrome: Vec<Rect>,
    /// clique sentido direto no mouse (quando o vídeo engole o clique)
    raw_down: bool,
    raw_last_click: Option<Instant>,
    /// arquivo pedido antes do VLC terminar de iniciar
    pending: Option<(Vec<Entry>, usize, i64)>,
    /// arquivos que chegaram de outra janela (abertos pelo Explorador)
    incoming: std::sync::mpsc::Receiver<Vec<String>>,
    error: Option<String>,
    settings: Settings,
    list: Vec<Entry>,
    index: usize,
    opened: bool,
    opened_at: Instant,

    /// quadro ainda não enviado para a GPU + desenhista (vivem no thread de desenho)
    gpu: Arc<std::sync::Mutex<GpuState>>,
    video_size: [usize; 2],
    light: ambient::Light,
    amb_tex: Option<TextureHandle>,
    amb_serial: u64,
    amb_step: Instant,
    /// a luz ainda está caminhando até a cor da cena
    amb_moving: bool,

    time_ms: i64,
    length_ms: i64,
    state: State,
    rate: f32,
    sub_delay: i64,
    audio_delay: i64,
    fullscreen: bool,
    last_activity: Instant,
    menu: Option<Menu>,
    seek_drag: Option<f32>,
    seek_target: Option<(i64, Instant)>,
    osd: Option<(String, Instant)>,
    end_at: Option<Instant>,
    last_save: Instant,
    pending_click: Option<Instant>,
    last_title: String,
    first_frame_seen: bool,
    /// tela de ajustes aberta (qual aba) e onde ela está
    panel: Option<panel::Tab>,
    panel_rect: Option<Rect>,
    /// ajustes já aplicados ao player: compara para saber o que mudou
    applied: Option<Settings>,
    /// quanto a legenda está levantada agora (pixels do arquivo)
    sub_margin: i32,
    dirty_at: Option<Instant>,
    restart_at: Option<Instant>,
    /// ação esperando a tecla nova
    rebinding: Option<keys::Action>,
    /// controles por cima do vídeo há pouco (a leitura da tela pode estar um quadro atrasada)
    covered: Vec<(Rect, Instant)>,
    /// parte da altura da imagem escondida embaixo pelo zoom
    hidden_below: f32,
    paused_by_focus: bool,
    want_fullscreen: bool,
    logo: Option<TextureHandle>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, incoming: std::sync::mpsc::Receiver<Vec<String>>) -> App {
        let ctx = cc.egui_ctx.clone();
        let settings = Settings::load();
        ACCENT_COLOR.store(to_u32(settings.look.accent), Ordering::Relaxed);
        BG_COLOR.store(to_u32(settings.look.background), Ordering::Relaxed);
        setup_style(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(settings.look.scale);
        // modo direto: o VLC desenha numa janela filha, como no VLC normal (fluido e com as cores certas)
        let native = if settings.video_mode == "compativel" || std::env::var_os("LAMPIAO_COMPAT").is_some() {
            None
        } else {
            use raw_window_handle::HasWindowHandle;
            match cc.window_handle() {
                Ok(h) => match native::VideoWindow::new(h.as_raw()) {
                    Ok(mut w) => {
                        w.show(false);
                        Some(w)
                    }
                    Err(e) => {
                        eprintln!("[lampiao] janela do vídeo: {}", e);
                        None
                    }
                },
                Err(e) => {
                    eprintln!("[lampiao] sem handle da janela: {}", e);
                    None
                }
            }
        };
        let window_id = native.as_ref().map(|w| w.handle());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let c2 = ctx.clone();
            let r = Player::new(window_id, move || c2.request_repaint());
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        let (list, index, start) = parse_args(std::env::args().skip(1).collect());
        let pending = if list.is_empty() { None } else { Some((list, index, start)) };
        let opening = pending.is_some();
        App {
            player: None,
            player_rx: Some(rx),
            native,
            snap: Arc::new(Mutex::new(Snap::default())),
            crop_px: (0, 0),
            src_size: None,
            snap_on: Arc::new(AtomicBool::new(false)),
            chrome: Vec::new(),
            raw_down: false,
            raw_last_click: None,
            pending,
            incoming,
            error: None,
            settings,
            list: Vec::new(),
            index: 0,
            opened: opening,
            opened_at: Instant::now(),
            gpu: Arc::new(std::sync::Mutex::new(GpuState::default())),
            video_size: [0, 0],
            light: ambient::Light::default(),
            amb_tex: None,
            amb_serial: 0,
            amb_step: Instant::now(),
            amb_moving: false,
            time_ms: 0,
            length_ms: 0,
            state: State::Idle,
            rate: 1.0,
            sub_delay: 0,
            audio_delay: 0,
            fullscreen: false,
            last_activity: Instant::now(),
            menu: None,
            seek_drag: None,
            seek_target: None,
            osd: None,
            end_at: None,
            last_save: Instant::now(),
            pending_click: None,
            last_title: String::new(),
            first_frame_seen: false,
            panel: std::env::var("LAMPIAO_PAINEL").ok().and_then(|v| panel::Tab::ALL.get(v.parse::<usize>().ok()?).copied()),
            panel_rect: None,
            applied: None,
            sub_margin: 0,
            dirty_at: None,
            restart_at: None,
            rebinding: None,
            covered: Vec::new(),
            hidden_below: 0.0,
            paused_by_focus: false,
            want_fullscreen: false,
            logo: None,
        }
    }

    /// VLC pronto? Abre o que estava esperando. Chegou arquivo de outra janela? Abre aqui.
    fn pump(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.player_rx {
            if let Ok(r) = rx.try_recv() {
                self.player_rx = None;
                match r {
                    Ok(p) => {
                        let p = Arc::new(p);
                        if self.native.is_some() {
                            spawn_snapshots(Arc::downgrade(&p), self.snap.clone(), self.snap_on.clone(), ctx.clone());
                        }
                        self.player = Some(p);
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.opened = false;
                    }
                }
            }
        }
        while let Ok(args) = self.incoming.try_recv() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            let (list, index, start) = parse_args(args);
            if !list.is_empty() {
                self.pending = Some((list, index, start));
                self.opened = true;
            }
        }
        if self.player.is_some() {
            if let Some((list, index, start)) = self.pending.take() {
                self.opened = false;
                self.list = list;
                let i = index.min(self.list.len() - 1);
                self.play_index(i, start);
            }
        }
    }

    fn current(&self) -> Option<&Entry> {
        if self.opened && self.pending.is_none() {
            self.list.get(self.index)
        } else {
            None
        }
    }

    fn save_position(&mut self) {
        let (t, len) = (self.time_ms, self.length_ms);
        let Some(key) = self.current().map(|e| e.key.clone()) else { return };
        if len > 0 && t > 15_000 && t < len - 45_000 {
            self.settings.remember(&key, t);
        } else if len > 0 && t >= len - 45_000 {
            self.settings.forget(&key);
        }
        self.settings.save();
    }

    fn play_index(&mut self, i: usize, start_ms: i64) {
        if self.opened {
            self.save_position();
        }
        let Some(entry) = self.list.get(i).cloned() else { return };
        self.index = i;
        let saved = if self.settings.play.resume { self.settings.positions.get(&entry.key).copied().unwrap_or(0) } else { 0 };
        let start = if start_ms >= 0 { start_ms } else { saved };
        let Some(p) = &self.player else { return };
        p.set_volume(self.settings.volume);
        p.set_mute(self.settings.muted);
        let name = format!("{} {}", entry.title, entry.target).to_lowercase();
        let hdr_name = (name.contains("hdr") || name.contains("2160p") || name.contains("uhd") || name.contains("dolby vision") || name.contains(".dv."))
            && !name.contains("sdr");
        p.set_hdr_hint(hdr_name);
        p.set_languages(&self.settings.audio.language, &self.settings.subs.language);
        p.set_sub_style(&self.settings.subs);
        match p.open(&entry.target, start) {
            Ok(()) => {
                self.opened = true;
                self.error = None;
                self.opened_at = Instant::now();
                self.time_ms = start.max(0);
                self.length_ms = 0;
                self.end_at = None;
                self.first_frame_seen = false;
                self.light.reset();
                {
                    let mut sn = self.snap.lock().unwrap();
                    sn.generation += 1;
                    sn.bars = (0.0, 0.0);
                }
                self.crop_px = (0, 0);
                self.sub_margin = 0;
                p.set_sub_margin(0);
                p.set_picture(&self.settings.picture);
                self.src_size = None;
                self.rate = self.settings.play.speed;
                p.set_rate(self.rate);
                self.sub_delay = 0;
                self.audio_delay = 0;
                if self.settings.play.start_fullscreen && !self.fullscreen {
                    self.want_fullscreen = true;
                }
                if start > 15_000 && start_ms < 0 {
                    self.show_osd(format!("Continuando de {}  ·  Home volta ao início", fmt_time(start)));
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let subs: Vec<&PathBuf> = paths.iter().filter(|p| SUB_EXT.contains(&ext_of(&p.to_string_lossy()).as_str())).collect();
        if !subs.is_empty() && self.opened {
            if let Some(p) = &self.player {
                for s in &subs {
                    p.add_subtitle_file(s);
                }
            }
            self.show_osd("Legenda adicionada".into());
            return;
        }
        let media: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| {
                let e = ext_of(&p.to_string_lossy());
                VIDEO_EXT.contains(&e.as_str()) || AUDIO_EXT.contains(&e.as_str())
            })
            .collect();
        if media.is_empty() {
            self.show_osd("Esse arquivo não é um vídeo".into());
            return;
        }
        if self.player.is_none() {
            let args = media.iter().map(|p| p.to_string_lossy().to_string()).collect();
            let (list, index, start) = parse_args(args);
            self.pending = Some((list, index, start));
            self.opened = true;
            return;
        }
        if media.len() == 1 {
            let (list, idx) = folder_playlist(&clean_path(&media[0].to_string_lossy()));
            self.list = list;
            self.play_index(idx, -1);
        } else {
            let mut m = media;
            m.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
            self.list = m.iter().map(|p| Entry::local(p)).collect();
            self.play_index(0, -1);
        }
    }

    fn open_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .add_filter("Vídeos", VIDEO_EXT)
            .add_filter("Áudio", AUDIO_EXT)
            .add_filter("Todos", &["*"])
            .pick_files();
        if let Some(f) = files {
            self.open_paths(f);
        }
    }

    fn open_sub_dialog(&mut self) {
        if let Some(f) = rfd::FileDialog::new().add_filter("Legendas", SUB_EXT).pick_file() {
            self.open_paths(vec![f]);
        }
    }

    fn show_osd(&mut self, s: String) {
        if !self.settings.look.notices {
            return;
        }
        self.osd = Some((s, Instant::now()));
    }

    fn toggle_pause(&mut self) {
        let Some(p) = &self.player else { return };
        match self.state {
            State::Playing | State::Buffering | State::Opening => p.set_pause(true),
            State::Ended | State::Stopped => {
                let i = self.index;
                self.play_index(i, 0);
            }
            _ => p.set_pause(false),
        }
    }

    fn seek(&mut self, ms: i64) {
        let Some(p) = &self.player else { return };
        let len = self.length_ms;
        let t = if len > 0 { ms.clamp(0, len - 500) } else { ms.max(0) };
        p.seek_ms(t);
        self.time_ms = t;
        self.seek_target = Some((t, Instant::now()));
        self.end_at = None;
    }

    fn seek_by(&mut self, delta: i64) {
        let t = self.seek_target.map(|s| s.0).unwrap_or(self.time_ms) + delta;
        self.seek(t);
        let sign = if delta >= 0 { "+" } else { "−" };
        self.show_osd(format!("{}{}s  ·  {}", sign, delta.abs() / 1000, fmt_time(t.max(0))));
    }

    fn set_volume(&mut self, v: i32) {
        self.settings.volume = v.clamp(0, self.settings.audio.max_volume);
        self.settings.muted = false;
        if let Some(p) = &self.player {
            p.set_mute(false);
            p.set_volume(self.settings.volume);
        }
        self.show_osd(format!("Volume {}%", self.settings.volume));
    }

    fn toggle_mute(&mut self) {
        self.settings.muted = !self.settings.muted;
        if let Some(p) = &self.player {
            p.set_mute(self.settings.muted);
        }
        self.show_osd(if self.settings.muted { "Sem som".into() } else { format!("Volume {}%", self.settings.volume) });
    }

    fn set_rate(&mut self, r: f32) {
        self.rate = (r * 100.0).round() / 100.0;
        self.rate = self.rate.clamp(0.25, 4.0);
        if let Some(p) = &self.player {
            p.set_rate(self.rate);
        }
        self.show_osd(format!("Velocidade {}×", format!("{}", self.rate).replace('.', ",")));
    }

    fn set_ambient(&mut self, v: f32) {
        self.settings.ambient = v;
        self.settings.save();
        let label = match v {
            x if x <= 0.0 => "desligado",
            x if x < 0.6 => "suave",
            x if x < 0.9 => "médio",
            _ => "forte",
        };
        self.show_osd(format!("Ambient light {}", label));
    }

    fn cycle_ambient(&mut self) {
        let levels = [0.0, 0.45, 0.75, 1.0];
        let cur = levels.iter().position(|l| (l - self.settings.ambient).abs() < 0.05).unwrap_or(2);
        self.set_ambient(levels[(cur + 1) % levels.len()]);
    }

    fn cycle_track(&mut self, audio: bool) {
        let Some(p) = &self.player else { return };
        let (tracks, cur) = if audio { (p.audio_tracks(), p.audio_track()) } else { (p.sub_tracks(), p.sub_track()) };
        if tracks.is_empty() {
            self.show_osd(if audio { "Sem faixas de áudio".into() } else { "Sem legendas".into() });
            return;
        }
        let i = tracks.iter().position(|t| t.id == cur).map(|i| (i + 1) % tracks.len()).unwrap_or(0);
        let t = &tracks[i];
        if audio {
            p.set_audio_track(t.id);
        } else {
            p.set_sub_track(t.id);
        }
        let what = if audio { "Áudio" } else { "Legenda" };
        self.show_osd(format!("{}: {}", what, clean_track(&t.name)));
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn next(&mut self) {
        if self.index + 1 < self.list.len() {
            let i = self.index + 1;
            self.play_index(i, -1);
        }
    }

    fn prev(&mut self) {
        if self.time_ms > 5000 && self.index > 0 && false {
            self.seek(0);
        } else if self.index > 0 {
            let i = self.index - 1;
            self.play_index(i, -1);
        }
    }

    // ---------------- quadros ----------------

    fn pull_frames(&mut self, ctx: &egui::Context) {
        let Some(p) = self.player.clone() else { return };
        let (amb, serial) = if self.native.is_some() {
            if self.opened && self.pending.is_none() {
                if let Some((w, h)) = self.src_size.or_else(|| p.video_size()) {
                    if self.src_size.is_none() {
                        self.src_size = Some((w, h));
                    }
                    // faixas pretas gravadas na imagem: corta no VLC para o ambient light ocupar esse espaço
                    // (a janela do vídeo é recortada para mostrar só a imagem; a legenda sobe para dentro dela)
                    let bars = if self.settings.light.cut_bars { self.snap.lock().unwrap().bars } else { (0.0, 0.0) };
                    let want = ((bars.0 * h as f32).round() as u32, (bars.1 * h as f32).round() as u32);
                    let crop = if want.0 + want.1 < h / 2 { want } else { (0, 0) };
                    // a legenda sobe para dentro da parte visível, mais o que o usuário pediu
                    let raise = if self.settings.subs.custom { self.settings.subs.raise } else { 0.0 } + self.hidden_below;
                    let margin = crop.1 as i32 + (raise * h as f32).round() as i32;
                    if margin != self.sub_margin {
                        // sem como subir a legenda, não esconde as faixas (a legenda pode estar nelas)
                        if p.set_sub_margin(margin) {
                            self.sub_margin = margin;
                            // um controle sendo arrastado não pode recriar o vídeo a cada passo
                            let wait = if crop == self.crop_px { 500 } else { 0 };
                            self.restart_at = Some(Instant::now() + Duration::from_millis(wait));
                            self.crop_px = crop;
                        }
                    } else {
                        self.crop_px = crop;
                    }
                    let h = h.saturating_sub(self.crop_px.0 + self.crop_px.1).max(1);
                    self.video_size = [w as usize, h as usize];
                    if matches!(p.state(), State::Playing | State::Paused) {
                        self.first_frame_seen = true;
                    }
                }
            }
            let on = self.first_frame_seen && self.settings.ambient > 0.0 && self.state == State::Playing;
            self.snap_on.store(on, Ordering::Relaxed);
            let mut sn = self.snap.lock().unwrap();
            sn.every = 1.0 / self.settings.light.rate.clamp(2.0, 60.0);
            sn.skip_subs = self.settings.light.skip_subs;
            (sn.amb.clone(), sn.serial)
        } else {
            let mut g = self.gpu.lock().unwrap();
            // buffers já desenhados voltam para o VLC
            for b in g.used.drain(..) {
                p.recycle(b);
            }
            if let Some(f) = p.take_frame() {
                self.video_size = [f.layout.width, f.layout.height];
                if let Some(old) = g.pending.replace(f) {
                    p.recycle(old.data);
                }
                self.first_frame_seen = true;
            }
            g.hdr = p.is_hdr();
            drop(g);
            p.ambient()
        };
        if serial != self.amb_serial && serial > 0 {
            self.amb_serial = serial;
            self.light.push(&amb, &self.settings.light);
            self.amb_moving = true;
        }
        let dt = self.amb_step.elapsed().as_secs_f32();
        // a janela pode redesenhar mais rápido que isso (mouse): a luz não precisa
        if self.amb_moving && self.settings.ambient > 0.0 && dt >= 0.012 {
            self.amb_step = Instant::now();
            self.amb_moving = self.light.step(dt, self.settings.light.tau);
            let px = self.light.pixels().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect();
            let img = egui::ColorImage::new([AMB_W, AMB_H], px);
            match &mut self.amb_tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.amb_tex = Some(ctx.load_texture("amb", img, TextureOptions::LINEAR)),
            }
        }
    }

    // ---------------- estado ----------------

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.player else { return };
        if !self.opened || self.pending.is_some() {
            return;
        }
        self.state = p.state();
        let t = p.time_ms();
        let len = p.length_ms();
        if len > 0 {
            self.length_ms = len;
        }
        // depois de um pulo o VLC demora para atualizar o tempo: segura o valor pedido
        match self.seek_target {
            Some((target, at)) if at.elapsed() < Duration::from_millis(1200) && (t - target).abs() > 1500 => {
                self.time_ms = target;
            }
            _ => {
                self.seek_target = None;
                if t >= 0 {
                    self.time_ms = t;
                }
            }
        }
        if self.state == State::Ended && self.end_at.is_none() {
            let key = self.current().map(|e| e.key.clone());
            if let Some(k) = key {
                self.settings.forget(&k);
                self.settings.save();
            }
            self.end_at = Some(Instant::now());
        }
        if let Some(at) = self.end_at {
            let more = self.index + 1 < self.list.len();
            match self.settings.play.at_end {
                AtEnd::Next if more && at.elapsed() > Duration::from_secs(self.settings.play.next_wait as u64) => {
                    self.end_at = None;
                    self.next();
                }
                AtEnd::Repeat => {
                    self.end_at = None;
                    let i = self.index;
                    self.play_index(i, 0);
                }
                AtEnd::Close if !more => ctx.send_viewport_cmd(ViewportCommand::Close),
                AtEnd::Close if at.elapsed() > Duration::from_secs(self.settings.play.next_wait as u64) => {
                    self.end_at = None;
                    self.next();
                }
                _ => {}
            }
        }
        if self.last_save.elapsed() > Duration::from_secs(5) {
            self.last_save = Instant::now();
            if self.state == State::Playing {
                self.save_position();
            }
        }
        let title = match self.current() {
            Some(e) => format!("{} — Lampião", e.title),
            None => "Lampião".into(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    // ---------------- teclado ----------------

    fn keys(&mut self, ctx: &egui::Context) {
        let (pressed, dropped) = ctx.input(|i| {
            let keys: Vec<(Key, egui::Modifiers)> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect();
            let dropped: Vec<PathBuf> = i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect();
            (keys, dropped)
        });
        if !dropped.is_empty() {
            self.open_paths(dropped);
        }
        if !pressed.is_empty() {
            self.last_activity = Instant::now();
        }
        if let Some(a) = self.rebinding {
            if let Some((k, m)) = pressed.first().copied() {
                self.rebinding = None;
                if k != Key::Escape {
                    let c = keys::combo(k, m);
                    if let Some(lost) = keys::assign(a, &c, &mut self.settings.keys) {
                        self.show_osd(format!("{} era de “{}”, que ficou sem atalho", keys::pretty(&c), lost));
                    }
                }
            }
            return;
        }
        // digitando num campo dos ajustes
        let typing = ctx.wants_keyboard_input();
        for (k, m) in pressed {
            if k == Key::Escape {
                if self.panel.is_some() {
                    self.panel = None;
                } else if self.menu.is_some() {
                    self.menu = None;
                } else if self.end_at.is_some() {
                    self.end_at = None;
                } else if self.fullscreen {
                    self.toggle_fullscreen(ctx);
                }
            } else if !typing {
                if let Some(a) = keys::find(k, m, &self.settings.keys) {
                    self.run(a, ctx);
                }
            }
        }
    }

    fn run(&mut self, a: keys::Action, ctx: &egui::Context) {
        use keys::Action::*;
        let [small, normal, big] = self.settings.play.jumps.map(|s| s as i64 * 1000);
        let vol = self.settings.audio.volume_step;
        match a {
            PlayPause => self.toggle_pause(),
            Forward => self.seek_by(normal),
            Back => self.seek_by(-normal),
            ForwardSmall => self.seek_by(small),
            BackSmall => self.seek_by(-small),
            ForwardBig => self.seek_by(big),
            BackBig => self.seek_by(-big),
            Start => self.seek(0),
            Frame => {
                if let Some(p) = &self.player {
                    p.next_frame();
                }
            }
            Next => self.next(),
            Prev => self.prev(),
            VolumeUp => self.set_volume(self.settings.volume + vol),
            VolumeDown => self.set_volume(self.settings.volume - vol),
            Mute => self.toggle_mute(),
            CycleAudio => self.cycle_track(true),
            CycleSubs => self.cycle_track(false),
            AudioEarlier => self.shift_audio(-50),
            AudioLater => self.shift_audio(50),
            SubsEarlier => self.shift_subs(-50),
            SubsLater => self.shift_subs(50),
            Ambient => self.cycle_ambient(),
            LightPreset => {
                let i = self.settings.light.preset().map(|i| (i + 1) % LIGHT_PRESETS.len()).unwrap_or(0);
                self.settings.light.apply_preset(i);
                self.show_osd(format!("Ambient light: {}", LIGHT_PRESETS[i].0.to_lowercase()));
            }
            FillMode => {
                let (f, name) = match self.settings.picture.fill {
                    Fill::Fit => (Fill::Imax, "IMAX 1,90:1"),
                    Fill::Imax => (Fill::Cover, "encher a tela"),
                    Fill::Cover => (Fill::Fit, "inteira"),
                };
                self.settings.picture.fill = f;
                self.show_osd(format!("Imagem: {}", name));
            }
            Fullscreen => self.toggle_fullscreen(ctx),
            Faster => self.set_rate(self.rate + 0.1),
            Slower => self.set_rate(self.rate - 0.1),
            NormalSpeed => self.set_rate(1.0),
            Open => self.open_dialog(),
            Settings => self.toggle_panel(),
        }
    }

    fn shift_subs(&mut self, ms: i64) {
        self.sub_delay += ms;
        if let Some(p) = &self.player {
            p.set_sub_delay_ms(self.sub_delay);
        }
        self.show_osd(format!("Atraso da legenda: {} ms", self.sub_delay));
    }

    fn shift_audio(&mut self, ms: i64) {
        self.audio_delay += ms;
        if let Some(p) = &self.player {
            p.set_audio_delay_ms(self.audio_delay);
        }
        self.show_osd(format!("Atraso do áudio: {} ms", self.audio_delay));
    }

    fn toggle_panel(&mut self) {
        self.menu = None;
        self.rebinding = None;
        self.panel = if self.panel.is_some() { None } else { Some(panel::Tab::Light) };
    }

    /// Aplica o que mudou nos ajustes, venha do painel, de um menu ou de um atalho
    fn apply_settings(&mut self, ctx: &egui::Context) {
        let Some(p) = self.player.clone() else { return };
        let s = self.settings.clone();
        let old = self.applied.take();
        let changed = |f: fn(&Settings) -> String| old.as_ref().is_none_or(|o| f(o) != f(&s));
        if changed(|s| format!("{:?}", s.light)) {
            p.set_light_rate(s.light.rate);
            self.light.retarget(&s.light);
            self.amb_moving = true;
        }
        if changed(|s| format!("{:?}", s.picture)) {
            p.set_picture(&s.picture);
        }
        if changed(|s| format!("{:?}{:?}{}{}", s.audio.bands, s.audio.preamp, s.audio.eq, s.audio.night)) {
            p.set_sound(&s.audio);
        }
        if changed(|s| format!("{}{}", s.audio.language, s.subs.language)) {
            p.set_languages(&s.audio.language, &s.subs.language);
        }
        // altura da legenda é tratada junto com as faixas pretas
        if changed(|s| format!("{}", s.audio.max_volume)) && s.volume > s.audio.max_volume {
            self.set_volume(s.audio.max_volume);
        }
        let style = |s: &Settings| {
            let c = if s.subs.custom { s.subs.clone() } else { Default::default() };
            format!("{} {:?} {} {} {}", c.scale, c.color, c.bold, c.outline, c.background)
        };
        if changed(style) {
            p.set_sub_style(&s.subs);
            if old.is_some() {
                self.restart_at = Some(Instant::now() + Duration::from_millis(500));
            }
        }
        if changed(|s| format!("{:?}{:?}", s.look.accent, s.look.background)) {
            ACCENT_COLOR.store(to_u32(s.look.accent), Ordering::Relaxed);
            BG_COLOR.store(to_u32(s.look.background), Ordering::Relaxed);
            style_visuals(ctx);
        }
        // a escala só muda depois de soltar o controle, senão ele foge do mouse
        if (ctx.zoom_factor() - s.look.scale).abs() > 0.001 && !ctx.input(|i| i.pointer.any_down()) {
            ctx.set_zoom_factor(s.look.scale);
        }
        if changed(|s| s.look.on_top.to_string()) && (old.is_some() || s.look.on_top) {
            let level = if s.look.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        }
        if old.as_ref().is_some_and(|o| *o != s) {
            self.dirty_at = Some(Instant::now());
        }
        let pause_unfocused = s.play.pause_unfocused;
        self.applied = Some(s);
        if self.dirty_at.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
            self.dirty_at = None;
            self.settings.save();
        }
        if self.restart_at.is_some_and(|t| Instant::now() >= t) && self.first_frame_seen {
            self.restart_at = None;
            if self.native.is_some() || self.opened {
                p.restart_video();
            }
        }
        if self.dirty_at.is_some() || self.restart_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if std::mem::take(&mut self.want_fullscreen) && !self.fullscreen {
            self.toggle_fullscreen(ctx);
        }
        if pause_unfocused {
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
            if !focused && self.state == State::Playing {
                self.paused_by_focus = true;
                p.set_pause(true);
            } else if focused && std::mem::take(&mut self.paused_by_focus) {
                p.set_pause(false);
            }
        }
    }
}

// ---------------- desenho ----------------

#[derive(Default)]
struct GpuState {
    renderer: Option<gpu::VideoGl>,
    pending: Option<vlc::VideoFrame>,
    used: Vec<Vec<u8>>,
    hdr: bool,
    failed: bool,
}

fn fit(area: Rect, size: [usize; 2]) -> Rect {
    let aspect = if size[0] > 0 && size[1] > 0 { size[0] as f32 / size[1] as f32 } else { 16.0 / 9.0 };
    let mut w = area.width();
    let mut h = w / aspect;
    if h > area.height() {
        h = area.height();
        w = h * aspect;
    }
    Rect::from_center_size(area.center(), vec2(w, h))
}

/// Onde fica a imagem inteira e a parte dela que aparece
fn frame_rects(area: Rect, size: [usize; 2], fill: Fill, zoom: f32) -> (Rect, Rect) {
    let whole = fit(area, size);
    let shown = match fill {
        Fill::Fit => whole,
        // quadro mais alto que a imagem: as laterais é que saem
        Fill::Imax if whole.width() / whole.height() > 1.9 => fit(area, [1900, 1000]),
        Fill::Imax => whole,
        Fill::Cover => area,
    };
    let k = (shown.width() / whole.width()).max(shown.height() / whole.height()).max(1.0) * zoom.clamp(1.0, 3.0);
    let img = Rect::from_center_size(area.center(), whole.size() * k);
    let vis = img.intersect(if zoom > 1.0 { area } else { shown });
    // diferença de arredondamento não é zoom
    if (img.width() - vis.width()).abs() < 0.5 && (img.height() - vis.height()).abs() < 0.5 { (img, img) } else { (img, vis) }
}

/// Gradiente vertical entre duas cores (para as barras de cima e de baixo)
fn vgradient(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
}

/// Malha com a miniatura do quadro esticada além do vídeo; a transparência
/// cai suavemente conforme se afasta da borda do vídeo.
fn glow_mesh(tex: egui::TextureId, video: Rect, reach: f32, falloff: f32, strength: f32) -> Shape {
    let reach = reach.max(1.0);
    let outer = video.expand(reach);
    let (nx, ny) = (56usize, 36usize);
    let mut m = Mesh::with_texture(tex);
    for j in 0..=ny {
        for i in 0..=nx {
            let u = i as f32 / nx as f32;
            let v = j as f32 / ny as f32;
            let pos = pos2(outer.left() + u * outer.width(), outer.top() + v * outer.height());
            // distância até o retângulo do vídeo (0 dentro dele)
            let dx = (video.left() - pos.x).max(pos.x - video.right()).max(0.0);
            let dy = (video.top() - pos.y).max(pos.y - video.bottom()).max(0.0);
            let d = ((dx * dx + dy * dy).sqrt() / reach).min(1.0);
            let k = 1.0 - d * d * (3.0 - 2.0 * d);
            let a = (strength * k.powf(falloff)).clamp(0.0, 1.0);
            // a textura cobre só a área do vídeo; fora dela repete a borda (clamp)
            let tu = ((pos.x - video.left()) / video.width()).clamp(0.0, 1.0);
            let tv = ((pos.y - video.top()) / video.height()).clamp(0.0, 1.0);
            let c = (a * 255.0) as u8;
            m.vertices.push(egui::epaint::Vertex {
                pos,
                uv: pos2(0.03 + tu * 0.94, 0.04 + tv * 0.92),
                color: Color32::from_rgba_premultiplied(c, c, c, c),
            });
        }
    }
    let w = (nx + 1) as u32;
    for j in 0..ny as u32 {
        for i in 0..nx as u32 {
            let a = j * w + i;
            m.add_triangle(a, a + 1, a + w);
            m.add_triangle(a + 1, a + w + 1, a + w);
        }
    }
    Shape::mesh(m)
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        self.pull_frames(ctx);
        self.poll(ctx);
        self.keys(ctx);
        self.apply_settings(ctx);

        let moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down());
        if moved {
            self.last_activity = Instant::now();
        }
        let playing = matches!(self.state, State::Playing);
        let idle = playing && self.menu.is_none() && self.seek_drag.is_none() && self.last_activity.elapsed() > Duration::from_secs_f32(self.settings.look.hide_after);
        ctx.set_cursor_icon(if idle && self.panel.is_none() { egui::CursorIcon::None } else { egui::CursorIcon::Default });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg()))
            .show(ctx, |ui| self.draw(ui, ctx, idle));

        // animações (brilho trocando, barra sumindo)
        if self.amb_moving || !idle || self.osd.is_some() {
            // luz rápida precisa de mais quadros para não parecer travada
            let ms = if self.amb_moving && self.settings.light.tau < 0.3 { 16 } else { 33 };
            ctx.request_repaint_after(Duration::from_millis(ms));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_position();
        if let Some(p) = &self.player {
            p.stop();
        }
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, idle: bool) {
        let full = ui.max_rect();
        let painter = ui.painter().clone();
        let ambient = self.settings.ambient;
        let show_amb = ambient > 0.0 && self.first_frame_seen;

        // área do vídeo, com margem para o brilho aparecer
        let lc = &self.settings.light;
        let pad = match (show_amb, self.fullscreen) {
            (false, _) => 0.0,
            (_, true) => full.width().min(full.height()) * lc.pad_full,
            (_, false) => full.width().min(full.height()) * lc.pad_window,
        };
        let area = Rect::from_min_max(pos2(full.left() + pad, full.top() + pad + if pad > 20.0 && !self.fullscreen { 10.0 } else { 0.0 }), pos2(full.right() - pad, full.bottom() - pad));
        // `img` é a imagem inteira; `vrect` é a parte que aparece (menor quando há zoom)
        let (img, vrect) = frame_rects(area, self.video_size, self.settings.picture.fill, self.settings.picture.zoom);
        // espera o controle do zoom ser solto: mexer na legenda recria o vídeo
        if !ctx.input(|i| i.pointer.any_down()) {
            self.hidden_below = ((img.bottom() - vrect.bottom()) / img.height().max(1.0)).max(0.0);
        }

        // ---- ambient light ----
        if show_amb {
            if let Some(t) = self.amb_tex.as_ref().filter(|_| self.light.has_light()) {
                painter.add(glow_mesh(t.id(), vrect, lc.reach * full.width(), lc.falloff, ambient));
            }
        }

        self.chrome.clear();
        let radius = if pad > 4.0 { self.settings.picture.radius } else { 0.0 };
        let chrome_alpha = ctx.animate_value_with_time(Id::new("chrome"), if idle { 0.0 } else { 1.0 }, 0.22);
        let native_on = self.native.is_some() && self.opened && self.first_frame_seen && self.state != State::Error;
        if native_on && chrome_alpha > 0.01 {
            // no modo direto os controles ficam numa faixa sólida por cima do vídeo
            let top = Rect::from_min_max(full.min, pos2(full.right(), full.top() + 58.0)).intersect(vrect);
            let bottom = Rect::from_min_max(pos2(full.left(), full.bottom() - 88.0), full.max).intersect(vrect);
            for r in [top, bottom] {
                if r.is_positive() {
                    let rr = if pad > 0.0 { radius } else { 0.0 };
                    let cr = if r.top() <= vrect.top() + 0.5 {
                        egui::CornerRadius { nw: rr as u8, ne: rr as u8, sw: 0, se: 0 }
                    } else {
                        egui::CornerRadius { nw: 0, ne: 0, sw: rr as u8, se: rr as u8 }
                    };
                    painter.rect_filled(r, cr, Color32::from_rgb(12, 12, 14));
                    self.chrome.push(r);
                }
            }
        }

        // ---- vídeo (desenhado pela GPU) ----
        if self.native.is_none() && self.opened && self.first_frame_seen {
            let gpu = self.gpu.clone();
            let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let gl = painter.gl();
                let mut g = gpu.lock().unwrap();
                if g.renderer.is_none() && !g.failed {
                    match gpu::VideoGl::new(gl) {
                        Ok(r) => g.renderer = Some(r),
                        Err(e) => {
                            eprintln!("[lampiao] shader: {}", e);
                            g.failed = true;
                        }
                    }
                }
                if let Some(f) = g.pending.take() {
                    if let Some(r) = g.renderer.as_mut() {
                        r.upload(gl, &f);
                    }
                    g.used.push(f.data);
                }
                let vp = info.viewport_in_pixels();
                let ppp = info.pixels_per_point;
                if let Some(r) = &g.renderer {
                    r.draw(gl, [vp.width_px as f32, vp.height_px as f32], radius * ppp, g.hdr);
                }
            });
            painter.with_clip_rect(vrect).add(egui::PaintCallback { rect: img, callback: Arc::new(cb) });
        }

        // ---- cliques no vídeo ----
        let resp = ui.interact(full, Id::new("stage"), Sense::click());
        let (raw_click, raw_double) = self.raw_clicks(ctx, vrect, native_on);
        if resp.double_clicked() || raw_double {
            self.pending_click = None;
            self.toggle_fullscreen(ctx);
        } else if resp.clicked() || raw_click {
            if self.menu.is_some() {
                self.menu = None;
            } else if self.opened {
                self.pending_click = Some(Instant::now());
            }
        }
        if let Some(at) = self.pending_click {
            if at.elapsed() > Duration::from_millis(230) {
                self.pending_click = None;
                if self.settings.play.click_pauses {
                    self.toggle_pause();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
        let scroll = ctx.input(|i| i.raw_scroll_delta.y);
        if resp.hovered() && scroll != 0.0 && self.menu.is_none() {
            let up = scroll > 0.0;
            let step = self.settings.audio.volume_step;
            let jump = self.settings.play.jumps[0] as i64 * 1000;
            match self.settings.play.wheel {
                Wheel::Volume => self.set_volume(self.settings.volume + if up { step } else { -step }),
                Wheel::Seek => self.seek_by(if up { jump } else { -jump }),
                Wheel::Nothing => {}
            }
        }

        // ---- tela vazia ----
        if !self.opened {
            self.draw_empty(ui, full);
        }

        // ---- carregando / erro ----
        if self.opened && !self.first_frame_seen && self.error.is_none() {
            let t = ctx.input(|i| i.time) as f32;
            spinner(&painter, full.center(), t);
            if self.opened_at.elapsed() > Duration::from_secs(4) {
                painter.text(full.center() + vec2(0.0, 44.0), Align2::CENTER_CENTER, "Carregando…", FontId::proportional(13.0), DIM);
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.opened && matches!(self.state, State::Buffering | State::Opening) && self.seek_target.is_some() {
            let t = ctx.input(|i| i.time) as f32;
            spinner(&painter, vrect.center(), t);
        }
        if let Some(e) = self.error.clone() {
            painter.text(full.center() + vec2(0.0, 60.0), Align2::CENTER_CENTER, e, FontId::proportional(14.0), Color32::from_rgb(217, 112, 90));
        }
        if self.opened && self.state == State::Error {
            painter.text(full.center(), Align2::CENTER_CENTER, "O VLC não conseguiu abrir esse vídeo", FontId::proportional(15.0), Color32::from_rgb(217, 112, 90));
        }

        // ---- barras ----
        let alpha = chrome_alpha;
        if alpha > 0.01 && self.opened {
            self.draw_top(ui, full, alpha);
            self.draw_controls(ui, ctx, full, alpha);
        }

        self.draw_osd(&painter, full, ctx);
        self.draw_end_card(ui, full);
        self.draw_menu(ctx, full);
        self.draw_panel(ctx, full);

        // ---- janela do vídeo (modo direto) ----
        if self.native.is_some() && !native_on {
            self.snap.lock().unwrap().screen_rect = None;
        }
        if let Some(nw) = self.native.as_mut() {
            nw.show(native_on);
            if native_on {
                let ppp = ctx.pixels_per_point();
                let px = |v: f32| (v * ppp).round() as i32;
                // janela do tamanho do quadro inteiro (com as faixas pretas do arquivo), recortada na imagem
                let (bt, bb) = match self.src_size {
                    Some((_, sh)) if self.crop_px.0 + self.crop_px.1 > 0 => {
                        let k = img.height() / (sh - self.crop_px.0 - self.crop_px.1).max(1) as f32;
                        (self.crop_px.0 as f32 * k, self.crop_px.1 as f32 * k)
                    }
                    _ => (0.0, 0.0),
                };
                let (x0, y0) = (px(vrect.left()), px(vrect.top()));
                let (x1, y1) = (px(vrect.right()), px(vrect.bottom()));
                let (fl, fr) = (px(img.left()), px(img.right()));
                let (ft, fb) = (px(img.top() - bt), px(img.bottom() + bb));
                let holes: Vec<(i32, i32, i32, i32)> = self
                    .chrome
                    .iter()
                    .map(|r| r.intersect(vrect))
                    .filter(|r| r.is_positive())
                    .map(|r| (px(r.left()) - x0, px(r.top()) - y0, px(r.width()).max(1), px(r.height()).max(1)))
                    .collect();
                // área que o ambient light lê: o quadro inteiro até decidir as faixas, depois só a imagem
                {
                    let whole = self.crop_px.0 + self.crop_px.1 == 0 && img == vrect;
                    let cap = if whole { Rect::from_min_max(pos2(vrect.left(), vrect.top() - bt), pos2(vrect.right(), vrect.bottom() + bb)) } else { vrect };
                    let now = Instant::now();
                    self.covered.retain(|c| now.duration_since(c.1) < Duration::from_millis(150));
                    for r in self.chrome.iter().map(|r| r.intersect(cap)).filter(|r| r.is_positive()) {
                        match self.covered.iter_mut().find(|c| c.0 == r) {
                            Some(c) => c.1 = now,
                            None => self.covered.push((r, now)),
                        }
                    }
                    let covers = self
                        .covered
                        .iter()
                        .map(|(r, _)| {
                            let (w, h) = (cap.width().max(1.0), cap.height().max(1.0));
                            [(r.left() - cap.left()) / w, (r.top() - cap.top()) / h, (r.right() - cap.left()) / w, (r.bottom() - cap.top()) / h]
                        })
                        .collect();
                    let inner = ctx.input(|i| i.viewport().inner_rect);
                    let mut sn = self.snap.lock().unwrap();
                    sn.covers = covers;
                    sn.zoomed = img != vrect;
                    sn.screen_rect = inner.filter(|_| cap.height() > 8.0).map(|inner| {
                        (px(inner.left() + cap.left()), px(inner.top() + cap.top()), px(cap.width()), px(cap.height()))
                    });
                }
                let holes: Vec<_> = holes.into_iter().map(|(x, y, w, h)| (x + (x0 - fl), y + (y0 - ft), w, h)).collect();
                nw.place(fl, ft, fr - fl, fb - ft, (x0 - fl, y0 - ft, x1 - x0, y1 - y0), px(radius), &holes);
            }
        }
    }

    /// No Windows o clique em cima do vídeo pode não chegar ao app: lê o mouse direto
    fn raw_clicks(&mut self, ctx: &egui::Context, vrect: Rect, native_on: bool) -> (bool, bool) {
        if !native_on {
            return (false, false);
        }
        let (Some(down), Some((cx, cy))) = (native::left_down(), native::cursor_pos()) else { return (false, false) };
        let ppp = ctx.pixels_per_point();
        let (inner, focused, egui_has) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().focused.unwrap_or(true), i.pointer.hover_pos().is_some()));
        let Some(inner) = inner else { return (false, false) };
        let local = pos2(cx as f32 / ppp - inner.left(), cy as f32 / ppp - inner.top());
        let over = vrect.contains(local) && !self.chrome.iter().any(|r| r.contains(local)) && !self.panel_rect.is_some_and(|r| r.contains(local));
        let was = self.raw_down;
        self.raw_down = down;
        if over && focused {
            // mostra os controles quando o mouse mexe em cima do vídeo
            if ctx.data(|d| d.get_temp::<(i32, i32)>(Id::new("rawcur"))) != Some((cx, cy)) {
                ctx.data_mut(|d| d.insert_temp(Id::new("rawcur"), (cx, cy)));
                self.last_activity = Instant::now();
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // o egui já está recebendo o mouse: deixa com ele
        if egui_has || !over || !focused || self.menu.is_some() {
            return (false, false);
        }
        if was && !down {
            let now = Instant::now();
            let double = self.raw_last_click.is_some_and(|t| t.elapsed() < Duration::from_millis(350));
            self.raw_last_click = if double { None } else { Some(now) };
            self.last_activity = now;
            return (!double, double);
        }
        (false, false)
    }

    fn draw_empty(&mut self, ui: &mut egui::Ui, full: Rect) {
        let logo = self.logo.get_or_insert_with(|| {
            let bytes = include_bytes!("../assets/logo-192.rgba");
            let img = egui::ColorImage::from_rgba_unmultiplied([192, 192], bytes);
            ui.ctx().load_texture("logo", img, TextureOptions::LINEAR)
        });
        let logo_id = logo.id();
        let p = ui.painter();
        let c = full.center() - vec2(0.0, 40.0);
        p.image(logo_id, Rect::from_center_size(c, vec2(96.0, 96.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        p.text(c + vec2(0.0, 70.0), Align2::CENTER_CENTER, "Lampião", FontId::proportional(24.0), TEXT);
        p.text(c + vec2(0.0, 100.0), Align2::CENTER_CENTER, "Arraste um vídeo para cá ou abra um arquivo", FontId::proportional(14.0), DIM);
        let br = Rect::from_center_size(c + vec2(0.0, 148.0), vec2(170.0, 38.0));
        let r = ui.interact(br, Id::new("open-empty"), Sense::click());
        let fill = if r.hovered() { accent_hot() } else { accent() };
        p.rect_filled(br, 8.0, fill);
        icons::paint(p, Rect::from_center_size(br.left_center() + vec2(26.0, 0.0), vec2(18.0, 18.0)), Icon::Open, on_accent());
        p.text(br.center() + vec2(12.0, 0.0), Align2::CENTER_CENTER, "Abrir arquivo", FontId::proportional(14.0), on_accent());
        p.text(c + vec2(0.0, 196.0), Align2::CENTER_CENTER, "Ctrl+O", FontId::monospace(11.5), FAINT);
        if r.clicked() {
            self.open_dialog();
        }
    }

    fn draw_top(&mut self, ui: &mut egui::Ui, full: Rect, alpha: f32) {
        let p = ui.painter();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 76.0));
        vgradient(p, bar, with_alpha(Color32::BLACK, 0.62 * alpha), Color32::TRANSPARENT);
        let Some(e) = self.current().cloned().filter(|_| self.settings.look.show_title) else { return };
        p.text(pos2(full.left() + 22.0, full.top() + 24.0), Align2::LEFT_CENTER, &e.title, FontId::proportional(15.0), with_alpha(TEXT, alpha));
        if self.list.len() > 1 {
            p.text(
                pos2(full.left() + 22.0, full.top() + 44.0),
                Align2::LEFT_CENTER,
                format!("{} de {}", self.index + 1, self.list.len()),
                FontId::proportional(12.0),
                with_alpha(DIM, alpha),
            );
        }
    }

    fn icon_button(&mut self, ui: &mut egui::Ui, rect: Rect, icon: Icon, id: &str, on: bool, alpha: f32) -> egui::Response {
        let r = ui.interact(rect, Id::new(id), Sense::click());
        let p = ui.painter();
        if r.hovered() {
            p.rect_filled(rect, 7.0, with_alpha(Color32::WHITE, 0.10 * alpha));
        }
        let col = if on { accent() } else if r.hovered() { Color32::WHITE } else { with_alpha(Color32::from_rgb(225, 222, 215), 1.0) };
        icons::paint(p, rect.shrink(rect.width() * 0.2), icon, with_alpha(col, alpha));
        r
    }

    fn draw_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, full: Rect, alpha: f32) {
        let h = 118.0;
        let area = Rect::from_min_max(pos2(full.left(), full.bottom() - h), full.max);
        vgradient(ui.painter(), area, Color32::TRANSPARENT, with_alpha(Color32::BLACK, 0.78 * alpha));

        // ---- barra de tempo ----
        let bar = Rect::from_min_max(pos2(full.left() + 20.0, full.bottom() - 66.0), pos2(full.right() - 20.0, full.bottom() - 50.0));
        let resp = ui.interact(bar, Id::new("seek"), Sense::click_and_drag());
        let len = self.length_ms.max(1) as f32;
        let frac_at = |x: f32| ((x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        if resp.drag_started() || resp.is_pointer_button_down_on() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.seek_drag = Some(frac_at(pos.x));
            }
        }
        if let (Some(f), true) = (self.seek_drag, resp.drag_stopped() || resp.clicked() || !ctx.input(|i| i.pointer.any_down())) {
            self.seek_drag = None;
            self.seek((f * len) as i64);
        }
        let played = self.seek_drag.unwrap_or(self.time_ms as f32 / len);
        let hot = resp.hovered() || self.seek_drag.is_some();
        let th = if hot { 6.0 } else { 4.0 };
        let track = Rect::from_center_size(bar.center(), vec2(bar.width(), th));
        let p = ui.painter();
        p.rect_filled(track, th / 2.0, with_alpha(Color32::WHITE, 0.18 * alpha));
        let done = Rect::from_min_max(track.min, pos2(track.left() + track.width() * played.clamp(0.0, 1.0), track.bottom()));
        p.rect_filled(done, th / 2.0, with_alpha(accent(), alpha));
        if hot {
            p.circle_filled(pos2(done.right(), track.center().y), 7.0, with_alpha(accent(), alpha));
            if let Some(hp) = resp.hover_pos() {
                let t = (frac_at(hp.x) * len) as i64;
                let label = fmt_time(t);
                let galley = p.layout_no_wrap(label, FontId::monospace(12.0), TEXT);
                let tip = Rect::from_center_size(pos2(hp.x.clamp(bar.left() + 30.0, bar.right() - 30.0), bar.top() - 16.0), galley.size() + vec2(14.0, 8.0));
                p.rect_filled(tip, 5.0, Color32::from_rgba_unmultiplied(22, 22, 25, 235));
                p.galley(tip.min + vec2(7.0, 4.0), galley, TEXT);
            }
        }

        // ---- botões ----
        let y = full.bottom() - 26.0;
        let sz = vec2(36.0, 36.0);
        let mut x = full.left() + 16.0;
        let mut slot = |w: f32| {
            let r = Rect::from_center_size(pos2(x + w / 2.0, y), vec2(w, sz.y));
            x += w + 2.0;
            r
        };
        let playing = matches!(self.state, State::Playing | State::Buffering | State::Opening);
        let r = slot(36.0);
        if self.icon_button(ui, r, if playing { Icon::Pause } else { Icon::Play }, "play", false, alpha).clicked() {
            self.toggle_pause();
        }
        let r = slot(36.0);
        if self.icon_button(ui, r, Icon::Back10, "back10", false, alpha).clicked() {
            self.seek_by(self.settings.play.jumps[1] as i64 * -1000);
        }
        let r = slot(36.0);
        if self.icon_button(ui, r, Icon::Fwd10, "fwd10", false, alpha).clicked() {
            self.seek_by(self.settings.play.jumps[1] as i64 * 1000);
        }
        if self.list.len() > 1 {
            let r = slot(36.0);
            let rp = self.icon_button(ui, r, Icon::Prev, "prev", false, if self.index > 0 { alpha } else { alpha * 0.35 });
            if rp.clicked() {
                self.prev();
            }
            let r = slot(36.0);
            let has_next = self.index + 1 < self.list.len();
            let rn = self.icon_button(ui, r, Icon::Next, "next", false, if has_next { alpha } else { alpha * 0.35 });
            if rn.clicked() {
                self.next();
            }
            if let (true, Some(e)) = (rn.hovered() && has_next, self.list.get(self.index + 1)) {
                rn.on_hover_text(format!("Próximo: {}", e.title));
            }
        }
        // volume
        let vicon = if self.settings.muted || self.settings.volume == 0 {
            Icon::Mute
        } else if self.settings.volume < 50 {
            Icon::VolumeLow
        } else {
            Icon::Volume
        };
        let r = slot(36.0);
        let vr = self.icon_button(ui, r, vicon, "mute", false, alpha);
        if vr.clicked() {
            self.toggle_mute();
        }
        let vmax = self.settings.audio.max_volume as f32;
        let vol_area = Rect::from_center_size(pos2(x + 50.0, y), vec2(100.0, 24.0));
        let hover_vol = ui.rect_contains_pointer(vol_area.union(r));
        let show_w = ctx.animate_bool_with_time(Id::new("volw"), hover_vol || vr.hovered(), 0.18);
        if show_w > 0.02 {
            let vrect = Rect::from_min_size(pos2(x + 4.0, y - 2.0), vec2(88.0 * show_w, 4.0));
            let vresp = ui.interact(vol_area, Id::new("vol"), Sense::click_and_drag());
            if let Some(pos) = vresp.interact_pointer_pos() {
                if vresp.is_pointer_button_down_on() {
                    let f = ((pos.x - vrect.left()) / 88.0).clamp(0.0, 1.0);
                    let v = (f * vmax).round() as i32;
                    if v != self.settings.volume {
                        self.set_volume(v);
                    }
                }
            }
            let p = ui.painter();
            p.rect_filled(vrect, 2.0, with_alpha(Color32::WHITE, 0.2 * alpha * show_w));
            let level = if self.settings.muted { 0.0 } else { self.settings.volume as f32 / vmax };
            let lv = Rect::from_min_size(vrect.min, vec2(vrect.width() * level, 4.0));
            p.rect_filled(lv, 2.0, with_alpha(Color32::WHITE, alpha * show_w));
            // marca do 100%
            let m = vrect.left() + vrect.width() * (100.0 / vmax);
            p.line_segment([pos2(m, y - 6.0), pos2(m, y + 2.0)], Stroke::new(1.0_f32, with_alpha(Color32::WHITE, 0.35 * alpha * show_w)));
            x += 96.0 * show_w;
        }
        let tt = if self.settings.look.show_remaining {
            format!("{}  /  −{}", fmt_time(self.time_ms), fmt_time(self.length_ms - self.time_ms))
        } else {
            format!("{}  /  {}", fmt_time(self.time_ms), fmt_time(self.length_ms))
        };
        ui.painter().text(pos2(x + 8.0, y), Align2::LEFT_CENTER, tt, FontId::monospace(12.5), with_alpha(TEXT, alpha));

        // direita
        let mut rx = full.right() - 16.0;
        let mut rslot = |w: f32| {
            let r = Rect::from_center_size(pos2(rx - w / 2.0, y), vec2(w, sz.y));
            rx -= w + 2.0;
            r
        };
        let r = rslot(36.0);
        if self.icon_button(ui, r, if self.fullscreen { Icon::Windowed } else { Icon::Fullscreen }, "fs", false, alpha).clicked() {
            self.toggle_fullscreen(ctx);
        }
        let r = rslot(36.0);
        if self.icon_button(ui, r, Icon::Settings, "settings", self.panel.is_some(), alpha).on_hover_text("Ajustes").clicked() {
            self.toggle_panel();
        }
        let menus = [
            (Icon::Glow, Menu::Ambient, self.settings.ambient > 0.0),
            (Icon::Speed, Menu::Speed, (self.rate - 1.0).abs() > 0.01),
            (Icon::Audio, Menu::Audio, false),
            (Icon::Subs, Menu::Subs, self.player.as_ref().map(|p| p.sub_track() >= 0).unwrap_or(false)),
        ];
        for (icon, m, on) in menus {
            let r = rslot(36.0);
            if self.icon_button(ui, r, icon, &format!("menu{:?}", icon), on || self.menu == Some(m), alpha).clicked() {
                self.menu = if self.menu == Some(m) { None } else { Some(m) };
                self.panel = None;
            }
        }
        if self.list.len() > 1 {
            let r = rslot(36.0);
            if self.icon_button(ui, r, Icon::List, "list", self.menu == Some(Menu::List), alpha).clicked() {
                self.menu = if self.menu == Some(Menu::List) { None } else { Some(Menu::List) };
            }
        }
        let r = rslot(36.0);
        if self.icon_button(ui, r, Icon::Open, "open", false, alpha).on_hover_text("Abrir (Ctrl+O)").clicked() {
            self.open_dialog();
        }
    }

    fn draw_osd(&mut self, p: &egui::Painter, full: Rect, ctx: &egui::Context) {
        let Some((text, at)) = &self.osd else { return };
        let age = at.elapsed().as_secs_f32();
        let life = if text.starts_with("Continuando") { 4.0 } else { 1.3 };
        if age > life {
            self.osd = None;
            return;
        }
        let a = if age > life - 0.3 { (life - age) / 0.3 } else { 1.0 };
        let galley = p.layout_no_wrap(text.clone(), FontId::proportional(14.0), TEXT);
        let r = Rect::from_center_size(pos2(full.center().x, full.top() + 86.0), galley.size() + vec2(24.0, 14.0));
        self.chrome.push(r);
        p.rect_filled(r, 8.0, Color32::from_rgba_unmultiplied(20, 20, 23, (215.0 * a) as u8));
        p.galley(r.min + vec2(12.0, 7.0), galley, with_alpha(TEXT, a));
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn draw_end_card(&mut self, ui: &mut egui::Ui, full: Rect) {
        let Some(at) = self.end_at else { return };
        let Some(next) = self.list.get(self.index + 1).cloned() else { return };
        let auto = matches!(self.settings.play.at_end, AtEnd::Next | AtEnd::Close);
        let left = self.settings.play.next_wait as f32 - at.elapsed().as_secs_f32();
        let card = Rect::from_min_size(pos2(full.right() - 380.0, full.bottom() - 260.0), vec2(350.0, 128.0));
        self.chrome.push(card);
        let p = ui.painter();
        p.rect_filled(card, 12.0, Color32::from_rgba_unmultiplied(26, 27, 31, 240));
        p.rect_stroke(card, 12.0, Stroke::new(1.0_f32, Color32::from_rgb(48, 50, 56)), egui::StrokeKind::Inside);
        let label = if auto { format!("Próximo em {}s", left.ceil().max(0.0)) } else { "Próximo".into() };
        p.text(card.min + vec2(18.0, 24.0), Align2::LEFT_CENTER, label, FontId::proportional(12.0), DIM);
        let galley = p.layout(next.title.clone(), FontId::proportional(14.5), TEXT, card.width() - 36.0);
        p.galley(card.min + vec2(18.0, 38.0), galley, TEXT);
        let b1 = Rect::from_min_size(pos2(card.right() - 150.0, card.bottom() - 46.0), vec2(132.0, 32.0));
        let b2 = Rect::from_min_size(pos2(card.right() - 248.0, card.bottom() - 46.0), vec2(90.0, 32.0));
        let r1 = ui.interact(b1, Id::new("endnext"), Sense::click());
        let r2 = ui.interact(b2, Id::new("endstay"), Sense::click());
        let p = ui.painter();
        p.rect_filled(b1, 7.0, if r1.hovered() { accent_hot() } else { accent() });
        p.text(b1.center(), Align2::CENTER_CENTER, "Assistir agora", FontId::proportional(13.0), on_accent());
        if r2.hovered() {
            p.rect_filled(b2, 7.0, with_alpha(Color32::WHITE, 0.08));
        }
        p.text(b2.center(), Align2::CENTER_CENTER, "Ficar aqui", FontId::proportional(13.0), DIM);
        if r1.clicked() {
            self.end_at = None;
            self.next();
        }
        if r2.clicked() {
            self.end_at = None; // só fecha o cartão
        }
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    fn draw_menu(&mut self, ctx: &egui::Context, full: Rect) {
        let Some(menu) = self.menu else { return };
        let Some(player) = &self.player else { return };
        let anchor = pos2(full.right() - 16.0, full.bottom() - 58.0);
        let mut close = false;
        let mut action: Option<Box<dyn FnOnce(&mut App)>> = None;

        let (title, items): (&str, Vec<(String, bool, Box<dyn FnOnce(&mut App)>)>) = match menu {
            Menu::Subs => {
                let cur = player.sub_track();
                let mut v: Vec<(String, bool, Box<dyn FnOnce(&mut App)>)> = player
                    .sub_tracks()
                    .into_iter()
                    .map(|t| {
                        let id = t.id;
                        let label = if id < 0 { "Desligada".to_string() } else { clean_track(&t.name) };
                        (label, id == cur, Box::new(move |a: &mut App| {
                            if let Some(p) = &a.player {
                                p.set_sub_track(id);
                            }
                        }) as Box<dyn FnOnce(&mut App)>)
                    })
                    .collect();
                if v.is_empty() {
                    v.push(("Sem legendas neste vídeo".into(), false, Box::new(|_| {})));
                }
                v.push(("Abrir arquivo de legenda…".into(), false, Box::new(|a: &mut App| a.open_sub_dialog())));
                ("Legendas", v)
            }
            Menu::Audio => {
                let cur = player.audio_track();
                let v = player
                    .audio_tracks()
                    .into_iter()
                    .map(|t| {
                        let id = t.id;
                        let label = if id < 0 { "Sem áudio".to_string() } else { clean_track(&t.name) };
                        (label, id == cur, Box::new(move |a: &mut App| {
                            if let Some(p) = &a.player {
                                p.set_audio_track(id);
                            }
                        }) as Box<dyn FnOnce(&mut App)>)
                    })
                    .collect();
                ("Áudio", v)
            }
            Menu::Speed => {
                let v = [0.5_f32, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]
                    .into_iter()
                    .map(|r| {
                        let label = if (r - 1.0).abs() < 0.01 { "Normal".to_string() } else { format!("{}×", r).replace('.', ",") };
                        (label, (self.rate - r).abs() < 0.01, Box::new(move |a: &mut App| a.set_rate(r)) as Box<dyn FnOnce(&mut App)>)
                    })
                    .collect();
                ("Velocidade", v)
            }
            Menu::Ambient => {
                let mut v: Vec<(String, bool, Box<dyn FnOnce(&mut App)>)> = [(0.0_f32, "Desligado"), (0.45, "Suave"), (0.75, "Médio"), (1.0, "Forte")]
                    .into_iter()
                    .map(|(l, name)| {
                        (name.to_string(), (self.settings.ambient - l).abs() < 0.05, Box::new(move |a: &mut App| a.set_ambient(l)) as Box<dyn FnOnce(&mut App)>)
                    })
                    .collect();
                for (i, p) in LIGHT_PRESETS.iter().enumerate() {
                    v.push((format!("Modo {}", p.0.to_lowercase()), self.settings.light.preset() == Some(i), Box::new(move |a: &mut App| a.settings.light.apply_preset(i)) as Box<dyn FnOnce(&mut App)>));
                }
                v.push(("Todos os ajustes…".into(), false, Box::new(|a: &mut App| a.panel = Some(panel::Tab::Light))));
                ("Ambient light", v)
            }
            Menu::List => {
                let v = self
                    .list
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e.title.clone(), i == self.index, Box::new(move |a: &mut App| a.play_index(i, -1)) as Box<dyn FnOnce(&mut App)>))
                    .collect();
                ("Lista", v)
            }
        };

        let width: f32 = if menu == Menu::List { 420.0 } else { 300.0 };
        let row_h = 32.0;
        let max_rows = ((full.height() - 200.0) / row_h).max(4.0) as usize;
        let shown = items.len().min(max_rows);
        let height = 40.0 + shown as f32 * row_h + 8.0;
        let rect = Rect::from_min_size(pos2(anchor.x - width, anchor.y - height), vec2(width, height));

        self.chrome.push(rect);
        egui::Area::new(Id::new("menu"))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (_, painter) = ui.allocate_painter(rect.size(), Sense::hover());
                painter.rect_filled(rect, 10.0, Color32::from_rgba_unmultiplied(24, 25, 28, 246));
                painter.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, Color32::from_rgb(46, 48, 54)), egui::StrokeKind::Inside);
                painter.text(rect.min + vec2(16.0, 22.0), Align2::LEFT_CENTER, title.to_uppercase(), FontId::proportional(11.0), FAINT);
                let scroll_rect = Rect::from_min_max(rect.min + vec2(6.0, 38.0), rect.max - vec2(6.0, 6.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(scroll_rect));
                egui::ScrollArea::vertical().max_height(scroll_rect.height()).show(&mut child, |ui| {
                    for (i, (label, sel, run)) in items.into_iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(scroll_rect.width() - 4.0, row_h), Sense::click());
                        let p = ui.painter();
                        if resp.hovered() {
                            p.rect_filled(r, 6.0, with_alpha(Color32::WHITE, 0.07));
                        }
                        if sel {
                            let c = r.left_center() + vec2(14.0, 0.0);
                            p.line_segment([c + vec2(-5.0, 0.0), c + vec2(-1.5, 3.5)], Stroke::new(1.8_f32, accent()));
                            p.line_segment([c + vec2(-1.5, 3.5), c + vec2(5.0, -4.0)], Stroke::new(1.8_f32, accent()));
                        }
                        let galley = p.layout(label, FontId::proportional(13.5), if sel { accent() } else { TEXT }, r.width() - 40.0);
                        let gy = r.center().y - galley.size().y.min(row_h) / 2.0;
                        p.with_clip_rect(r).galley(pos2(r.left() + 30.0, gy), galley, TEXT);
                        if resp.clicked() {
                            action = Some(run);
                            close = true;
                        }
                        let _ = i;
                    }
                });
            });
        if let Some(a) = action {
            a(self);
        }
        // clique fora fecha
        let clicked_outside = ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().map(|p| !rect.contains(p)).unwrap_or(false));
        if close || (clicked_outside && !ctx.input(|i| i.pointer.interact_pos().map(|p| p.y > full.bottom() - 50.0).unwrap_or(false))) {
            self.menu = None;
        }
    }
}

#[derive(Default)]
struct Snap {
    amb: Vec<u8>,
    serial: u64,
    /// faixas pretas detectadas (fração da altura em cima e embaixo)
    bars: (f32, f32),
    generation: u64,
    /// onde o vídeo aparece na tela (pixels físicos): o ambient light lê dali
    screen_rect: Option<(i32, i32, i32, i32)>,
    /// controles por cima dessa área
    covers: Vec<ambient::Cover>,
    zoomed: bool,
    /// intervalo pedido entre leituras (s) e quantas por segundo estão saindo de verdade
    every: f32,
    measured: f32,
    skip_subs: bool,
}

/// Linhas pretas em cima e embaixo de uma miniatura RGBA (faixas gravadas no arquivo)
fn detect_bars(px: &[u8], w: usize, h: usize) -> Option<(usize, usize)> {
    let dark = |y: usize| {
        let row = &px[y * w * 4..(y + 1) * w * 4];
        let mut max = 0u8;
        let mut sum = 0u32;
        for c in row.chunks_exact(4) {
            let m = c[0].max(c[1]).max(c[2]);
            max = max.max(m);
            sum += m as u32;
        }
        max < 28 && sum / (w as u32).max(1) < 10
    };
    let top = (0..h).take_while(|&y| dark(y)).count();
    let bot = (0..h).rev().take_while(|&y| dark(y)).count();
    // imagem toda escura (fade, cena noturna) não diz nada
    // legendas costumam ficar na faixa de baixo: vale a de cima, espelhada (letterbox é sempre centralizado)
    if top == 0 || top * 2 >= h * 45 / 100 || bot > top + 2 + h / 40 {
        return None;
    }
    Some((top, top))
}

/// Modo direto: tira uma miniatura do vídeo algumas vezes por segundo para o ambient light
fn spawn_snapshots(player: Weak<Player>, out: Arc<Mutex<Snap>>, on: Arc<AtomicBool>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let path = std::env::temp_dir().join(format!("lampiao-amb-{}.png", std::process::id()));
        let mut serial = 0u64;
        let mut generation = u64::MAX;
        // faixas: precisa ver a mesma medida algumas vezes; depois só diminui (cena clara mostra a imagem inteira)
        let mut cand: Option<((usize, usize), Instant)> = None;
        let mut best: Option<(f32, f32)> = None;
        let mut cost = Duration::ZERO;
        let mut last = Instant::now();
        loop {
            let every = Duration::from_secs_f32(out.lock().unwrap().every.clamp(0.016, 0.5));
            // nunca passa da metade do tempo lendo: num PC lento a leitura cai, o vídeo não
            std::thread::sleep(every.saturating_sub(cost).max(cost));
            let began = Instant::now();
            let Some(p) = player.upgrade() else { break };
            let g = out.lock().unwrap().generation;
            if g != generation {
                generation = g;
                cand = None;
                best = None;
            }
            if !on.load(Ordering::Relaxed) && best.is_some() {
                continue;
            }
            // lê a tela (Windows); a foto do VLC fica de reserva, porque faz a legenda piscar
            let (rect, covers, zoomed, skip_subs) = {
                let o = out.lock().unwrap();
                (o.screen_rect, o.covers.clone(), o.zoomed, o.skip_subs)
            };
            let mut from_screen = true;
            let shot = match rect.and_then(|r| native::capture(r, 256)) {
                Some(s) => Some(s),
                None if cfg!(windows) && rect.is_some() => None,
                None => {
                    from_screen = false;
                    vlc_snapshot(&p, &path)
                }
            };
            drop(p);
            let Some((px, w, h)) = shot else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            // com controles por cima ou zoom, as bordas lidas não são as do arquivo
            let blocked = from_screen && (!covers.is_empty() || zoomed);
            let now = if blocked { None } else { detect_bars(&px, w, h) };
            if std::env::var_os("LAMPIAO_DEBUG").is_some() { eprintln!("[snap] {}x{} barras {:?} corte {:?}", w, h, now, best); }
            // decide o corte uma vez por arquivo: mesma medida por ~3 s e proporção de cinema
            if best.is_none() {
                if let Some(b) = now.filter(|b| b.0 + b.1 > 0) {
                    let aspect = w as f32 / (h - b.0 - b.1) as f32;
                    let cinema = [1.85_f32, 2.0, 2.2, 2.35, 2.39, 2.4].iter().any(|a| (aspect - a).abs() < 0.07);
                    match cand {
                        Some((c, n)) if c.0.abs_diff(b.0) <= 1 && c.1.abs_diff(b.1) <= 1 => cand = Some((c, n)),
                        _ => cand = Some((b, Instant::now())),
                    }
                    if let Some((c, n)) = cand {
                        if n.elapsed() > Duration::from_secs(3) && cinema {
                            // fração da altura (meia linha a mais: a borda da miniatura é borrada)
                            best = Some(((c.0 as f32 + 0.5) / h as f32, (c.1 as f32 + 0.5) / h as f32));
                        }
                    }
                }
            }
            // ambient light só da parte com imagem. Uma cena escura em cima parece faixa preta por um
            // instante: só corta uma medida que se repete, senão a área lida (e a luz) muda sozinha
            let (t, b) = match (best, cand) {
                // a tela já mostra só a imagem; a miniatura do VLC pode vir com ou sem as faixas
                (Some(_), _) if from_screen => (0, 0),
                (Some(_), _) => now.unwrap_or((0, 0)),
                (None, Some((c, n))) if !blocked && n.elapsed() > Duration::from_millis(900) => c,
                _ => (0, 0),
            };
            let hh = h - t - b;
            let mut amb = ambient::sample(&px[t * w * 4..(t + hh) * w * 4], w, hh, skip_subs);
            if from_screen {
                ambient::uncover(&mut amb, &covers);
            }
            cost = began.elapsed();
            let gap = last.elapsed().as_secs_f32().max(0.001);
            last = Instant::now();
            serial += 1;
            {
                let mut o = out.lock().unwrap();
                if o.generation != generation {
                    continue;
                }
                o.amb = amb;
                o.measured += (1.0 / gap - o.measured) * 0.1;
                o.serial = serial;
                o.bars = best.unwrap_or((0.0, 0.0));
            }
            ctx.request_repaint();
        }
        let _ = std::fs::remove_file(&path);
    });
}

fn vlc_snapshot(p: &Player, path: &std::path::Path) -> Option<(Vec<u8>, usize, usize)> {
    let _ = std::fs::remove_file(path);
    if !p.snapshot(path, 256) {
        return None;
    }
    // o VLC grava o arquivo um instante depois
    for _ in 0..15 {
        if let Ok(b) = std::fs::read(path) {
            if b.len() > 64 && b.ends_with(&[0xAE, 0x42, 0x60, 0x82]) {
                return decode_small_png(&b);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    None
}

fn decode_small_png(bytes: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let bpp = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        _ => return None,
    };
    let mut rgba = vec![255u8; w * h * 4];
    for i in 0..w * h {
        rgba[i * 4..i * 4 + 3].copy_from_slice(&buf[i * bpp..i * bpp + 3]);
    }
    Some((rgba, w, h))
}

fn spinner(p: &egui::Painter, c: Pos2, t: f32) {
    let n = 40;
    let start = t * 5.0;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = start + i as f32 / n as f32 * 4.2;
            c + vec2(a.cos(), a.sin()) * 18.0
        })
        .collect();
    p.circle_stroke(c, 18.0, Stroke::new(3.0_f32, with_alpha(Color32::WHITE, 0.14)));
    p.add(Shape::line(pts, Stroke::new(3.0_f32, accent())));
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("plex".into(), Arc::new(FontData::from_static(include_bytes!("../assets/PlexSans-Regular.ttf"))));
    fonts.font_data.insert("plexmono".into(), Arc::new(FontData::from_static(include_bytes!("../assets/PlexMono-Regular.ttf"))));
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "plex".into());
    fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "plexmono".into());
    ctx.set_fonts(fonts);
    style_visuals(ctx);
}

fn style_visuals(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = bg();
    v.window_fill = PANEL;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = accent();
    v.selection.stroke = Stroke::new(1.0_f32, on_accent());
    v.slider_trailing_fill = true;
    v.widgets.inactive.bg_fill = Color32::from_rgb(66, 68, 75);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 44, 49);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 56, 62);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(84, 86, 92));
    v.widgets.active.weak_bg_fill = Color32::from_rgb(64, 66, 72);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.visuals.handle_shape = egui::style::HandleShape::Circle;
    });
}

const INSTANCE_PORT: u16 = 47_652;

/// Se já existe um Lampião aberto, manda os arquivos para ele e devolve true.
fn forward_to_running(args: &[String]) -> bool {
    use std::io::Write;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], INSTANCE_PORT));
    match std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
        Ok(mut s) => {
            let msg = format!("LAMPIAO1\n{}\n", args.join("\u{1f}"));
            s.write_all(msg.as_bytes()).is_ok()
        }
        Err(_) => false,
    }
}

fn listen_for_others(tx: std::sync::mpsc::Sender<Vec<String>>) {
    use std::io::{BufRead, BufReader};
    let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", INSTANCE_PORT)) else { return };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut r = BufReader::new(stream);
            let mut head = String::new();
            let mut body = String::new();
            if r.read_line(&mut head).is_ok() && head.trim() == "LAMPIAO1" && r.read_line(&mut body).is_ok() {
                let args: Vec<String> = body.trim_end_matches('\n').split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect();
                let _ = tx.send(args);
            }
        }
    });
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--nova-janela") && forward_to_running(&args) {
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    listen_for_others(tx);
    let icon = {
        let bytes = include_bytes!("../assets/icon-64.rgba");
        egui::IconData { rgba: bytes.to_vec(), width: 64, height: 64 }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Lampião")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([640.0, 400.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon)),
        vsync: true,
        ..Default::default()
    };
    eframe::run_native("Lampião", options, Box::new(move |cc| Ok(Box::new(App::new(cc, rx)))))
}
