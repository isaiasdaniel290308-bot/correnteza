//! Servidor de vídeo local para o player interno.
//! Entrega o arquivo com suporte a Range e, se o torrent ainda está baixando,
//! segura a resposta até as peças daquele trecho chegarem.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tiny_http::{Header, Request, Response, Server, StatusCode};

use crate::mkv;
use crate::Qbt;

pub struct Entry {
    hash: String,
    dirs: Vec<String>,
    rel: String,
    file_offset: u64,
    size: u64,
    piece_size: u64,
    complete: AtomicBool,
    fonts: Mutex<Vec<(String, Arc<Vec<u8>>)>>,
}

pub type PieceFetcher = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

pub struct Shared {
    pub port: u16,
    pub secret: String,
    entries: Mutex<HashMap<String, Arc<Entry>>>,
    pieces: Mutex<HashMap<String, (Instant, Arc<Vec<u8>>)>>,
    fetch: PieceFetcher,
}

#[derive(Clone)]
pub struct Media(pub Arc<Shared>);

impl std::ops::Deref for Media {
    type Target = Shared;
    fn deref(&self) -> &Shared {
        &self.0
    }
}

fn random_hex(n: usize) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    while s.len() < n {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        h.write_usize(s.len());
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s.truncate(n);
    s
}

/// Acha o arquivo no disco (pasta final ou temporária, com ou sem .!qB)
pub fn resolve(dirs: &[String], rel: &str) -> Option<PathBuf> {
    for d in dirs.iter().filter(|d| !d.is_empty()) {
        let mut p = PathBuf::from(d);
        for part in rel.split(['/', '\\']) {
            p.push(part);
        }
        if p.is_file() {
            return Some(p);
        }
        let inc = PathBuf::from(format!("{}.!qB", p.to_string_lossy()));
        if inc.is_file() {
            return Some(inc);
        }
    }
    None
}

/// Busca o estado das peças no qBittorrent usando o cliente já logado
pub fn qbt_fetcher(app: &AppHandle) -> PieceFetcher {
    let app = app.clone();
    Arc::new(move |hash: &str| {
        let qbt = app.state::<Qbt>();
        let base = qbt.base.lock().unwrap().clone();
        let client = qbt.client.lock().unwrap().clone();
        let url = format!("{}/api/v2/torrents/pieceStates", base);
        let hash = hash.to_string();
        let body = tauri::async_runtime::block_on(async move {
            client
                .get(url)
                .query(&[("hash", hash)])
                .header("Referer", &base)
                .send()
                .await
                .ok()?
                .text()
                .await
                .ok()
        })?;
        serde_json::from_str(&body).ok()
    })
}

pub fn start(port: u16, fetch: PieceFetcher) -> Media {
    let server = Server::http(("127.0.0.1", port)).expect("servidor de vídeo");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let media = Media(Arc::new(Shared {
        port,
        secret: random_hex(24),
        entries: Mutex::new(HashMap::new()),
        pieces: Mutex::new(HashMap::new()),
        fetch,
    }));
    let m = media.clone();
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let m = m.clone();
            std::thread::spawn(move || handle_request(&m, req));
        }
    });
    media
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn plain(status: u16, msg: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(msg)
        .with_status_code(StatusCode(status))
        .with_header(header("Access-Control-Allow-Origin", "*"))
}

fn mime_for(path: &Path) -> &'static str {
    let ext = path
        .to_string_lossy()
        .trim_end_matches(".!qB")
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "ts" | "m2ts" => "video/mp2t",
        "avi" => "video/x-msvideo",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Estado das peças do torrent (0 = falta, 1 = baixando, 2 = pronto), com cache curto
fn piece_states(media: &Media, hash: &str) -> Option<Arc<Vec<u8>>> {
    if let Some((t, v)) = media.pieces.lock().unwrap().get(hash) {
        if t.elapsed() < Duration::from_millis(600) {
            return Some(v.clone());
        }
    }
    let v = Arc::new((media.fetch)(hash)?);
    media
        .pieces
        .lock()
        .unwrap()
        .insert(hash.to_string(), (Instant::now(), v.clone()));
    Some(v)
}

/// Quantos bytes seguidos já existem a partir de `from` (posição no arquivo)
fn available_from(e: &Entry, from: u64, states: &[u8]) -> u64 {
    if e.piece_size == 0 {
        return e.size - from;
    }
    let abs = e.file_offset + from;
    let first = (abs / e.piece_size) as usize;
    let mut q = first;
    while q < states.len() && states[q] == 2 {
        q += 1;
    }
    if q == first {
        return 0;
    }
    let end = ((q as u64) * e.piece_size).min(e.file_offset + e.size);
    end.saturating_sub(abs)
}

fn file_done(e: &Entry, states: &[u8]) -> bool {
    if e.piece_size == 0 {
        return true;
    }
    let a = (e.file_offset / e.piece_size) as usize;
    let b = ((e.file_offset + e.size.max(1) - 1) / e.piece_size) as usize;
    b < states.len() && states[a..=b].iter().all(|&s| s == 2)
}

fn handle_request(media: &Media, req: Request) {
    if req.method() == &tiny_http::Method::Options {
        let _ = req.respond(
            plain(204, "")
                .with_header(header("Access-Control-Allow-Headers", "Range"))
                .with_header(header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")),
        );
        return;
    }
    let url = req.url().to_string();
    if std::env::var_os("CORRENTEZA_DEBUG").is_some() {
        let range = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Range"))
            .map(|h| h.value.to_string())
            .unwrap_or_default();
        eprintln!("[media] {} {} {}", req.method(), url, range);
    }
    let parts: Vec<&str> = url.trim_start_matches('/').split('/').collect();
    if parts.len() < 3 || parts[0] != media.secret {
        let _ = req.respond(plain(404, "não encontrado"));
        return;
    }
    let Some(entry) = media.entries.lock().unwrap().get(parts[2]).cloned() else {
        let _ = req.respond(plain(404, "não encontrado"));
        return;
    };
    match parts[1] {
        "f" => serve_font(
            req,
            &entry,
            parts.get(3).and_then(|s| s.parse().ok()).unwrap_or(0),
        ),
        "v" => serve_video(media, req, &entry),
        _ => {
            let _ = req.respond(plain(404, "não encontrado"));
        }
    }
}

fn serve_font(req: Request, e: &Entry, i: usize) {
    let fonts = e.fonts.lock().unwrap();
    let Some((name, data)) = fonts.get(i) else {
        let _ = req.respond(plain(404, "fonte não encontrada"));
        return;
    };
    let resp = Response::from_data(data.as_ref().clone())
        .with_header(header("Content-Type", mime_for(Path::new(name))))
        .with_header(header("Access-Control-Allow-Origin", "*"))
        .with_header(header("Cache-Control", "max-age=3600"));
    let _ = req.respond(resp);
}

fn parse_range(req: &Request, size: u64) -> Option<(u64, u64)> {
    let h = req.headers().iter().find(|h| h.field.equiv("Range"))?;
    let v = h.value.as_str().trim();
    let v = v.strip_prefix("bytes=")?;
    let first = v.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return Some((size.saturating_sub(n), size - 1));
    }
    let a: u64 = a.parse().ok()?;
    let b: u64 = if b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    Some((a, b))
}

fn serve_video(media: &Media, req: Request, e: &Entry) {
    let size = e.size;
    let Some(path) = resolve(&e.dirs, &e.rel) else {
        let _ = req.respond(plain(404, "arquivo ainda não existe no disco"));
        return;
    };
    let ranged = req.headers().iter().any(|h| h.field.equiv("Range"));
    let (start, mut end) = parse_range(&req, size).unwrap_or((0, size.saturating_sub(1)));
    if start >= size {
        let _ = req.respond(
            plain(416, "fora do arquivo")
                .with_header(header("Content-Range", &format!("bytes */{}", size))),
        );
        return;
    }

    // Arquivo incompleto: espera as peças do começo do trecho pedido
    if !e.complete.load(Ordering::Relaxed) {
        let deadline = Instant::now() + Duration::from_secs(240);
        loop {
            match piece_states(media, &e.hash) {
                Some(states) => {
                    if file_done(e, &states) {
                        e.complete.store(true, Ordering::Relaxed);
                        break;
                    }
                    let avail = available_from(e, start, &states);
                    if avail > 0 {
                        end = end.min(start + avail - 1);
                        break;
                    }
                }
                None => {
                    // sem resposta do qBittorrent: entrega o que existir no disco
                    break;
                }
            }
            if Instant::now() > deadline {
                let _ = req.respond(plain(503, "essa parte ainda não baixou"));
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    let mut f = match File::open(&path) {
        Ok(f) => f,
        Err(err) => {
            let _ = req.respond(plain(500, &err.to_string()));
            return;
        }
    };
    let disk_len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if disk_len == 0 || start >= disk_len {
        let _ = req.respond(plain(503, "essa parte ainda não baixou"));
        return;
    }
    end = end.min(disk_len - 1);
    if f.seek(SeekFrom::Start(start)).is_err() {
        let _ = req.respond(plain(500, "erro lendo o arquivo"));
        return;
    }
    let len = end - start + 1;
    let status = if ranged { 206 } else { 200 };
    let mut resp = Response::new(
        StatusCode(status),
        vec![
            header("Content-Type", mime_for(Path::new(&e.rel))),
            header("Accept-Ranges", "bytes"),
            header("Access-Control-Allow-Origin", "*"),
            header(
                "Access-Control-Expose-Headers",
                "Content-Range, Content-Length",
            ),
            header("Cache-Control", "no-store"),
        ],
        Box::new(f.take(len)) as Box<dyn Read + Send>,
        Some(len as usize),
        None,
    );
    if ranged {
        resp.add_header(header(
            "Content-Range",
            &format!("bytes {}-{}/{}", start, end, size),
        ));
    }
    let _ = req.respond(resp);
}

// ---------------- comandos ----------------

#[derive(Serialize, Debug)]
pub struct Opened {
    pub token: String,
    pub url: String,
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn media_open(
    media: State<'_, Media>,
    hash: String,
    dirs: Vec<String>,
    rel: String,
    file_offset: u64,
    size: u64,
    piece_size: u64,
    complete: bool,
) -> Opened {
    media.open(hash, dirs, rel, file_offset, size, piece_size, complete)
}

impl Media {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &self,
        hash: String,
        dirs: Vec<String>,
        rel: String,
        file_offset: u64,
        size: u64,
        piece_size: u64,
        complete: bool,
    ) -> Opened {
        let token = random_hex(16);
        self.entries.lock().unwrap().insert(
            token.clone(),
            Arc::new(Entry {
                hash,
                dirs,
                rel,
                file_offset,
                size,
                piece_size,
                complete: AtomicBool::new(complete),
                fonts: Mutex::new(Vec::new()),
            }),
        );
        let url = format!("http://127.0.0.1:{}/{}/v/{}", self.port, self.secret, token);
        Opened { token, url }
    }

    pub fn probe(&self, token: &str, limit: Option<u64>) -> Result<Probe, String> {
        let entry = self
            .entries
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .ok_or("vídeo não registrado")?;
        let base_url = format!("http://127.0.0.1:{}/{}/f/{}", self.port, self.secret, token);
        probe_blocking(&entry, limit, &base_url)
    }
}

#[tauri::command]
pub fn media_close(media: State<'_, Media>, token: String) {
    media.entries.lock().unwrap().remove(&token);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubTrack {
    id: String,
    label: String,
    language: String,
    language_name: String,
    codec: String,
    default: bool,
    forced: bool,
    content: String,
    external: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    container: String,
    tracks: Vec<mkv::Track>,
    duration_ms: f64,
    subtitles: Vec<SubTrack>,
    fonts: Vec<String>,
    read_until: u64,
    complete: bool,
}

/// Lê faixas, legendas e fontes. `limit`: bytes já baixados em sequência desde o começo.
#[tauri::command]
pub async fn media_probe(
    app: AppHandle,
    token: String,
    limit: Option<u64>,
) -> Result<Probe, String> {
    let media = app.state::<Media>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || media.probe(&token, limit))
        .await
        .map_err(|e| e.to_string())?
}

fn probe_blocking(e: &Entry, limit: Option<u64>, font_base: &str) -> Result<Probe, String> {
    let path = resolve(&e.dirs, &e.rel).ok_or("arquivo ainda não existe no disco")?;
    let lower = e.rel.to_lowercase();
    let is_mkv = lower.ends_with(".mkv") || lower.ends_with(".webm") || lower.ends_with(".mka");
    let limit = if e.complete.load(Ordering::Relaxed) {
        None
    } else {
        limit
    };

    let mut probe = Probe {
        container: if is_mkv {
            "matroska".into()
        } else {
            lower.rsplit('.').next().unwrap_or("").into()
        },
        tracks: vec![],
        duration_ms: 0.0,
        subtitles: vec![],
        fonts: vec![],
        read_until: 0,
        complete: true,
    };

    if is_mkv {
        let parsed = mkv::parse(&path, limit).map_err(|e| e.to_string())?;
        for t in parsed.tracks.iter().filter(|t| t.kind == "subtitle") {
            let text_based =
                t.codec.starts_with("S_TEXT") || t.codec == "S_ASS" || t.codec == "S_SSA";
            if !text_based {
                continue; // PGS/VobSub (imagem) não dá pra desenhar aqui
            }
            probe.subtitles.push(SubTrack {
                id: format!("mkv:{}", t.number),
                label: track_label(t),
                language: t.language.clone(),
                language_name: lang_name(&t.language),
                codec: t.codec.clone(),
                default: t.default,
                forced: t.forced,
                content: mkv::build_ass(t, &parsed.events),
                external: false,
            });
        }
        let mut fonts = e.fonts.lock().unwrap();
        if fonts.len() < parsed.fonts.len() {
            *fonts = parsed
                .fonts
                .into_iter()
                .map(|f| (f.name, Arc::new(f.data)))
                .collect();
        }
        probe.fonts = (0..fonts.len())
            .map(|i| format!("{}/{}", font_base, i))
            .collect();
        probe.tracks = parsed.tracks;
        probe.duration_ms = parsed.duration_ms;
        probe.read_until = parsed.read_until;
        probe.complete = parsed.complete;
    }

    // legendas soltas na mesma pasta (Nome do episódio.pt-BR.srt etc.)
    if let (Some(dir), Some(stem)) = (path.parent(), Path::new(&e.rel).file_stem()) {
        let stem = stem.to_string_lossy().to_lowercase();
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut found: Vec<PathBuf> = rd
                .flatten()
                .map(|d| d.path())
                .filter(|p| {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    let ext_ok = [".srt", ".ass", ".ssa", ".vtt"]
                        .iter()
                        .any(|x| n.ends_with(x));
                    ext_ok && n.starts_with(&stem)
                })
                .collect();
            found.sort();
            for p in found {
                if let Some(content) = mkv::sidecar_to_ass(&p) {
                    let name = p.file_name().unwrap().to_string_lossy().to_string();
                    let middle = name
                        .get(stem.len()..)
                        .unwrap_or("")
                        .trim_matches('.')
                        .rsplit_once('.')
                        .map(|(a, _)| a.to_string())
                        .unwrap_or_default();
                    probe.subtitles.push(SubTrack {
                        id: format!("file:{}", name),
                        label: if middle.is_empty() {
                            "Arquivo de legenda".into()
                        } else {
                            lang_name(&middle)
                        },
                        language_name: lang_name(&middle),
                        language: middle,
                        codec: "external".into(),
                        default: false,
                        forced: false,
                        content,
                        external: true,
                    });
                }
            }
        }
    }
    Ok(probe)
}

fn track_label(t: &mkv::Track) -> String {
    if !t.name.trim().is_empty() {
        return t.name.trim().to_string();
    }
    let lang = lang_name(&t.language);
    if lang.is_empty() {
        format!("Faixa {}", t.number)
    } else {
        lang
    }
}

pub fn lang_name(code: &str) -> String {
    let c = code.to_lowercase();
    let base = c.split(['-', '_']).next().unwrap_or("");
    let br = c.contains("br");
    match base {
        "por" | "pt" => {
            if br || c == "por" {
                "Português".into()
            } else {
                "Português (PT)".into()
            }
        }
        "eng" | "en" => "Inglês".into(),
        "jpn" | "ja" => "Japonês".into(),
        "spa" | "es" => "Espanhol".into(),
        "fre" | "fra" | "fr" => "Francês".into(),
        "ger" | "deu" | "de" => "Alemão".into(),
        "ita" | "it" => "Italiano".into(),
        "rus" | "ru" => "Russo".into(),
        "ara" | "ar" => "Árabe".into(),
        "chi" | "zho" | "zh" => "Chinês".into(),
        "kor" | "ko" => "Coreano".into(),
        "und" | "" => String::new(),
        _ => code.to_string(),
    }
}
