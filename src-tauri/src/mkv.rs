//! Leitor mínimo de Matroska (.mkv): tira as faixas, legendas (ASS/SSA/SRT)
//! e fontes anexadas, sem decodificar vídeo. Funciona com arquivo ainda
//! baixando: para de ler quando encontra uma parte que não chegou (zeros).

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::Serialize;

const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
const DURATION: u32 = 0x4489;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const LANGUAGE: u32 = 0x22_B59C;
const LANGUAGE_BCP47: u32 = 0x22_B59D;
const NAME: u32 = 0x536E;
const FLAG_DEFAULT: u32 = 0x88;
const FLAG_FORCED: u32 = 0x55AA;
const FLAG_ENABLED: u32 = 0xB9;
const VIDEO: u32 = 0xE0;
const PIXEL_W: u32 = 0xB0;
const PIXEL_H: u32 = 0xBA;
const ATTACHMENTS: u32 = 0x1941_A469;
const ATTACHED_FILE: u32 = 0x61A7;
const FILE_NAME: u32 = 0x466E;
const FILE_MIME: u32 = 0x4660;
const FILE_DATA: u32 = 0x465C;
const CLUSTER: u32 = 0x1F43_B675;
const CLUSTER_TS: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const BLOCK_DURATION: u32 = 0x9B;

const UNKNOWN: u64 = u64::MAX;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Track {
    pub number: u64,
    pub kind: String, // video | audio | subtitle
    pub codec: String,
    pub language: String,
    pub name: String,
    pub default: bool,
    pub forced: bool,
    pub width: u64,
    pub height: u64,
    #[serde(skip)]
    pub private: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SubEvent {
    pub track: u64,
    pub start_ms: i64,
    pub dur_ms: i64,
    pub data: Vec<u8>,
}

#[derive(Debug)]
pub struct Font {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub tracks: Vec<Track>,
    pub duration_ms: f64,
    pub events: Vec<SubEvent>,
    pub fonts: Vec<Font>,
    /// até onde o arquivo foi lido com sucesso (bytes)
    pub read_until: u64,
    pub complete: bool,
}

struct R {
    r: BufReader<File>,
    pos: u64,
    len: u64,
}

impl R {
    fn byte(&mut self) -> Option<u8> {
        let mut b = [0u8; 1];
        self.r.read_exact(&mut b).ok()?;
        self.pos += 1;
        Some(b[0])
    }

    /// ID do elemento (mantém os bits marcadores)
    fn id(&mut self) -> Option<u32> {
        let first = self.byte()?;
        let len = first.leading_zeros() + 1;
        if len > 4 {
            return None;
        }
        let mut v = first as u32;
        for _ in 1..len {
            v = (v << 8) | self.byte()? as u32;
        }
        Some(v)
    }

    /// Tamanho do elemento (tira o marcador). Todos os bits 1 = desconhecido.
    fn size(&mut self) -> Option<u64> {
        let first = self.byte()?;
        let len = first.leading_zeros() + 1;
        if len > 8 {
            return None;
        }
        let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
        let mut v = (first & mask) as u64;
        let mut all_ones = (first & mask) == mask;
        for _ in 1..len {
            let b = self.byte()?;
            all_ones &= b == 0xFF;
            v = (v << 8) | b as u64;
        }
        Some(if all_ones { UNKNOWN } else { v })
    }

    fn bytes(&mut self, n: u64) -> Option<Vec<u8>> {
        if n > 200 * 1024 * 1024 || self.pos + n > self.len {
            return None;
        }
        let mut v = vec![0u8; n as usize];
        self.r.read_exact(&mut v).ok()?;
        self.pos += n;
        Some(v)
    }

    fn uint(&mut self, n: u64) -> Option<u64> {
        if n > 8 {
            self.skip(n)?;
            return Some(0);
        }
        let mut v = 0u64;
        for _ in 0..n {
            v = (v << 8) | self.byte()? as u64;
        }
        Some(v)
    }

    fn float(&mut self, n: u64) -> Option<f64> {
        let b = self.bytes(n)?;
        Some(match n {
            4 => f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
            8 => f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            _ => 0.0,
        })
    }

    fn string(&mut self, n: u64) -> Option<String> {
        let b = self.bytes(n)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Some(String::from_utf8_lossy(&b[..end]).to_string())
    }

    fn skip(&mut self, n: u64) -> Option<()> {
        if self.pos + n > self.len {
            return None;
        }
        self.r.seek_relative(n as i64).ok()?;
        self.pos += n;
        Some(())
    }
}

fn is_top_level(id: u32) -> bool {
    matches!(
        id,
        CLUSTER
            | TRACKS
            | INFO
            | ATTACHMENTS
            | 0x114D_9B74
            | 0x1C53_BB6B
            | 0x1254_C367
            | 0x1043_A770
    )
}

/// `limit`: quantos bytes do começo do arquivo podem ser lidos com segurança
/// (para arquivos ainda baixando). None = arquivo inteiro.
pub fn parse(path: &Path, limit: Option<u64>) -> std::io::Result<Parsed> {
    let f = File::open(path)?;
    let file_len = f.metadata()?.len();
    let len = limit.map(|l| l.min(file_len)).unwrap_or(file_len);
    let mut r = R {
        r: BufReader::with_capacity(64 * 1024, f),
        pos: 0,
        len,
    };
    let mut out = Parsed::default();
    let mut scale: u64 = 1_000_000;
    let mut sub_tracks: Vec<u64> = Vec::new();

    // cabeçalho EBML
    let Some(id) = r.id() else { return Ok(out) };
    if id != 0x1A45_DFA3 {
        return Ok(out);
    }
    let Some(sz) = r.size() else { return Ok(out) };
    if r.skip(sz).is_none() {
        return Ok(out);
    }
    // segmento
    loop {
        let Some(id) = r.id() else { return Ok(out) };
        let Some(sz) = r.size() else { return Ok(out) };
        if id == SEGMENT {
            break;
        }
        if r.skip(sz).is_none() {
            return Ok(out);
        }
    }

    let mut pending: Option<u32> = None;
    let ok = (|| -> Option<()> {
        loop {
            let id = match pending.take() {
                Some(i) => i,
                None => {
                    if r.pos >= r.len {
                        return Some(());
                    }
                    r.id()?
                }
            };
            let sz = r.size()?;
            match id {
                INFO => {
                    let end = r.pos + sz;
                    while r.pos < end {
                        let cid = r.id()?;
                        let csz = r.size()?;
                        match cid {
                            TIMESTAMP_SCALE => scale = r.uint(csz)?.max(1),
                            DURATION => out.duration_ms = r.float(csz)?,
                            _ => r.skip(csz)?,
                        }
                    }
                }
                TRACKS => {
                    let end = r.pos + sz;
                    while r.pos < end {
                        let cid = r.id()?;
                        let csz = r.size()?;
                        if cid != TRACK_ENTRY {
                            r.skip(csz)?;
                            continue;
                        }
                        let tend = r.pos + csz;
                        let mut t = Track {
                            default: true,
                            language: "und".into(),
                            ..Default::default()
                        };
                        let mut enabled = true;
                        let mut bcp = String::new();
                        while r.pos < tend {
                            let eid = r.id()?;
                            let esz = r.size()?;
                            match eid {
                                TRACK_NUMBER => t.number = r.uint(esz)?,
                                TRACK_TYPE => {
                                    t.kind = match r.uint(esz)? {
                                        1 => "video",
                                        2 => "audio",
                                        0x11 => "subtitle",
                                        _ => "other",
                                    }
                                    .into()
                                }
                                CODEC_ID => t.codec = r.string(esz)?,
                                CODEC_PRIVATE => t.private = r.bytes(esz)?,
                                LANGUAGE => t.language = r.string(esz)?,
                                LANGUAGE_BCP47 => bcp = r.string(esz)?,
                                NAME => t.name = r.string(esz)?,
                                FLAG_DEFAULT => t.default = r.uint(esz)? != 0,
                                FLAG_FORCED => t.forced = r.uint(esz)? != 0,
                                FLAG_ENABLED => enabled = r.uint(esz)? != 0,
                                VIDEO => {
                                    let vend = r.pos + esz;
                                    while r.pos < vend {
                                        let vid = r.id()?;
                                        let vsz = r.size()?;
                                        match vid {
                                            PIXEL_W => t.width = r.uint(vsz)?,
                                            PIXEL_H => t.height = r.uint(vsz)?,
                                            _ => r.skip(vsz)?,
                                        }
                                    }
                                }
                                _ => r.skip(esz)?,
                            }
                        }
                        if !bcp.is_empty() {
                            t.language = bcp;
                        }
                        if enabled {
                            if t.kind == "subtitle" {
                                sub_tracks.push(t.number);
                            }
                            out.tracks.push(t);
                        }
                    }
                }
                ATTACHMENTS => {
                    let end = r.pos + sz;
                    while r.pos < end {
                        let cid = r.id()?;
                        let csz = r.size()?;
                        if cid != ATTACHED_FILE {
                            r.skip(csz)?;
                            continue;
                        }
                        let aend = r.pos + csz;
                        let (mut name, mut mime, mut data) =
                            (String::new(), String::new(), Vec::new());
                        while r.pos < aend {
                            let eid = r.id()?;
                            let esz = r.size()?;
                            match eid {
                                FILE_NAME => name = r.string(esz)?,
                                FILE_MIME => mime = r.string(esz)?,
                                FILE_DATA => data = r.bytes(esz)?,
                                _ => r.skip(esz)?,
                            }
                        }
                        let lname = name.to_lowercase();
                        let is_font = mime.contains("font")
                            || mime.contains("truetype")
                            || mime.contains("opentype")
                            || lname.ends_with(".ttf")
                            || lname.ends_with(".otf")
                            || lname.ends_with(".ttc")
                            || lname.ends_with(".woff")
                            || lname.ends_with(".woff2");
                        if is_font && !data.is_empty() {
                            out.fonts.push(Font { name, data });
                        }
                    }
                }
                CLUSTER => {
                    // sem legenda não precisa ler os blocos: pula o cluster inteiro
                    if sub_tracks.is_empty() && sz != UNKNOWN {
                        r.skip(sz)?;
                        out.read_until = r.pos;
                        continue;
                    }
                    let end = if sz == UNKNOWN { u64::MAX } else { r.pos + sz };
                    let mut cts: i64 = 0;
                    while r.pos < end && r.pos < r.len {
                        let cid = r.id()?;
                        if sz == UNKNOWN && is_top_level(cid) {
                            pending = Some(cid);
                            break;
                        }
                        let csz = r.size()?;
                        match cid {
                            CLUSTER_TS => cts = r.uint(csz)? as i64,
                            SIMPLE_BLOCK => {
                                read_block(&mut r, csz, cts, None, scale, &sub_tracks, &mut out)?
                            }
                            BLOCK_GROUP => {
                                let gend = r.pos + csz;
                                let mut block: Option<(u64, u64)> = None; // (pos, size)
                                let mut dur: Option<i64> = None;
                                while r.pos < gend {
                                    let gid = r.id()?;
                                    let gsz = r.size()?;
                                    match gid {
                                        BLOCK => {
                                            block = Some((r.pos, gsz));
                                            r.skip(gsz)?;
                                        }
                                        BLOCK_DURATION => dur = Some(r.uint(gsz)? as i64),
                                        _ => r.skip(gsz)?,
                                    }
                                }
                                if let Some((bpos, bsz)) = block {
                                    let back = r.pos;
                                    r.r.seek(SeekFrom::Start(bpos)).ok()?;
                                    r.pos = bpos;
                                    read_block(
                                        &mut r,
                                        bsz,
                                        cts,
                                        dur,
                                        scale,
                                        &sub_tracks,
                                        &mut out,
                                    )?;
                                    r.r.seek(SeekFrom::Start(back)).ok()?;
                                    r.pos = back;
                                }
                            }
                            _ => r.skip(csz)?,
                        }
                    }
                    out.read_until = r.pos;
                }
                _ => {
                    if sz == UNKNOWN {
                        return Some(());
                    }
                    r.skip(sz)?;
                }
            }
            out.read_until = r.pos;
        }
    })();
    out.complete = ok.is_some() && limit.is_none_or(|l| l >= file_len);
    Ok(out)
}

fn read_block(
    r: &mut R,
    size: u64,
    cluster_ts: i64,
    dur: Option<i64>,
    scale: u64,
    subs: &[u64],
    out: &mut Parsed,
) -> Option<()> {
    let start = r.pos;
    let track = r.size()?; // número da faixa usa o mesmo formato do tamanho
    if !subs.contains(&track) {
        return r.skip(size - (r.pos - start));
    }
    let rel = i16::from_be_bytes([r.byte()?, r.byte()?]) as i64;
    let _flags = r.byte()?;
    let data = r.bytes(size - (r.pos - start))?;
    let to_ms = |v: i64| (v as i128 * scale as i128 / 1_000_000) as i64;
    out.events.push(SubEvent {
        track,
        start_ms: to_ms(cluster_ts + rel),
        dur_ms: dur.map(to_ms).unwrap_or(3000),
        data,
    });
    Some(())
}

// ---------------- montar o .ass ----------------

fn ass_time(ms: i64) -> String {
    let ms = ms.max(0);
    let cs = (ms / 10) % 100;
    let s = (ms / 1000) % 60;
    let m = (ms / 60_000) % 60;
    let h = ms / 3_600_000;
    format!("{}:{:02}:{:02}.{:02}", h, m, s, cs)
}

const DEFAULT_HEADER: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nScaledBorderAndShadow: yes\nWrapStyle: 0\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Liberation Sans,64,&H00FFFFFF,&H000000FF,&H00101010,&H80000000,0,0,0,0,100,100,0,0,1,3.2,1.2,2,120,120,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

/// Converte texto SRT simples para a sintaxe do ASS
pub fn srt_text_to_ass(t: &str) -> String {
    let mut s = t.replace("\r\n", "\n").trim().to_string();
    for (a, b) in [
        ("<i>", "{\\i1}"),
        ("</i>", "{\\i0}"),
        ("<b>", "{\\b1}"),
        ("</b>", "{\\b0}"),
        ("<u>", "{\\u1}"),
        ("</u>", "{\\u0}"),
        ("<I>", "{\\i1}"),
        ("</I>", "{\\i0}"),
        ("<B>", "{\\b1}"),
        ("</B>", "{\\b0}"),
    ] {
        s = s.replace(a, b);
    }
    // tira outras tags HTML (ex.: <font color=...>)
    let mut clean = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => clean.push(c),
            _ => {}
        }
    }
    clean.replace('\n', "\\N")
}

pub fn build_ass(track: &Track, events: &[SubEvent]) -> String {
    let is_ass = track.codec == "S_TEXT/ASS"
        || track.codec == "S_TEXT/SSA"
        || track.codec == "S_ASS"
        || track.codec == "S_SSA";
    let mut out = String::new();
    if is_ass && !track.private.is_empty() {
        let header = String::from_utf8_lossy(&track.private).replace("\r\n", "\n");
        out.push_str(header.trim_end());
        out.push('\n');
        if !header.contains("[Events]") {
            out.push_str("\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
        }
    } else {
        out.push_str(DEFAULT_HEADER);
    }

    let mut lines: Vec<(i64, i64, String)> = Vec::new();
    for e in events.iter().filter(|e| e.track == track.number) {
        let text = String::from_utf8_lossy(&e.data).to_string();
        let start = ass_time(e.start_ms);
        let end = ass_time(e.start_ms + e.dur_ms);
        if is_ass {
            // ReadOrder, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text
            let parts: Vec<&str> = text.splitn(9, ',').collect();
            if parts.len() < 9 {
                continue;
            }
            let order: i64 = parts[0].trim().parse().unwrap_or(0);
            lines.push((
                order,
                e.start_ms,
                format!(
                    "Dialogue: {},{},{},{},{},{},{},{},{},{}",
                    parts[1],
                    start,
                    end,
                    parts[2],
                    parts[3],
                    parts[4],
                    parts[5],
                    parts[6],
                    parts[7],
                    parts[8]
                ),
            ));
        } else {
            lines.push((
                0,
                e.start_ms,
                format!(
                    "Dialogue: 0,{},{},Default,,0,0,0,,{}",
                    start,
                    end,
                    srt_text_to_ass(&text)
                ),
            ));
        }
    }
    if is_ass {
        lines.sort_by_key(|l| l.0);
    } else {
        lines.sort_by_key(|l| l.1);
    }
    for (_, _, l) in lines {
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// Arquivo de legenda solto (.srt/.ass/.ssa) ao lado do vídeo
pub fn sidecar_to_ass(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8(bytes.clone())
        .unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
    let text = text.trim_start_matches('\u{feff}').to_string();
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if ext == "ass" || ext == "ssa" {
        return Some(text);
    }
    if ext != "srt" && ext != "vtt" {
        return None;
    }
    let mut out = String::from(DEFAULT_HEADER);
    let norm = text.replace("\r\n", "\n");
    for block in norm.split("\n\n") {
        let mut lines = block.lines().filter(|l| !l.trim().is_empty()).peekable();
        let mut timing = None;
        let mut body = Vec::new();
        while let Some(l) = lines.next() {
            if timing.is_none() && l.contains("-->") {
                timing = Some(l.to_string());
            } else if timing.is_some() {
                body.push(l);
            }
        }
        let Some(t) = timing else { continue };
        let mut it = t.split("-->");
        let (Some(a), Some(b)) = (it.next(), it.next()) else {
            continue;
        };
        let (Some(s), Some(e)) = (
            parse_srt_time(a),
            parse_srt_time(b.split_whitespace().next().unwrap_or("")),
        ) else {
            continue;
        };
        out.push_str(&format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
            ass_time(s),
            ass_time(e),
            srt_text_to_ass(&body.join("\n"))
        ));
    }
    Some(out)
}

fn parse_srt_time(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.len() {
        3 => (
            parts[0].parse::<i64>().ok()?,
            parts[1].parse::<i64>().ok()?,
            parts[2],
        ),
        2 => (0, parts[0].parse::<i64>().ok()?, parts[1]),
        _ => return None,
    };
    let secf: f64 = sec.parse().ok()?;
    Some(h * 3_600_000 + m * 60_000 + (secf * 1000.0).round() as i64)
}
