//! Ajustes e posições salvas (onde parou em cada vídeo)

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Ambient light: como a luz reage e como ela aparece
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct LightCfg {
    /// tempo de resposta em segundos (0 = acompanha cada leitura)
    pub tau: f32,
    /// leituras da imagem por segundo
    pub rate: f32,
    /// até onde a luz chega, em fração da largura da tela
    pub reach: f32,
    /// queda da luz: menor = mais cheia, maior = mais concentrada na borda
    pub falloff: f32,
    /// raio do desfoque na miniatura
    pub blur: usize,
    pub saturation: f32,
    pub brightness: f32,
    pub contrast: f32,
    /// 0 = deixa a luz clara como a cena, 1 = segura bastante as cenas claras
    pub limit: f32,
    pub skip_flashes: bool,
    pub skip_subs: bool,
    /// luz de uma cor só, em vez da cor do vídeo
    pub fixed: bool,
    pub fixed_color: [u8; 3],
    /// espaço em volta do vídeo (fração do menor lado), em janela e em tela cheia
    pub pad_window: f32,
    pub pad_full: f32,
    /// descontar as faixas pretas gravadas no arquivo
    pub cut_bars: bool,
}

impl Default for LightCfg {
    fn default() -> Self {
        LightCfg {
            tau: 0.03,
            rate: 30.0,
            reach: 0.24,
            falloff: 1.6,
            blur: 2,
            saturation: 1.3,
            brightness: 0.95,
            contrast: 1.0,
            limit: 0.0,
            skip_flashes: false,
            skip_subs: true,
            fixed: false,
            fixed_color: [255, 190, 120],
            pad_window: 0.075,
            pad_full: 0.0,
            cut_bars: true,
        }
    }
}

/// Modos prontos: (nome, explicação, resposta, desfoque, limite, ignora clarões)
pub const LIGHT_PRESETS: [(&str, &str, f32, usize, f32, bool); 4] = [
    ("Instantâneo", "acompanha cada quadro, como no YouTube", 0.03, 2, 0.0, false),
    ("Rápido", "quase na hora, com a borda amaciada", 0.15, 2, 0.2, false),
    ("Calmo", "desliza de uma cena para a outra", 0.9, 3, 0.6, true),
    ("Muito calmo", "muda devagar, quase sem chamar atenção", 2.0, 4, 0.7, true),
];

impl LightCfg {
    pub fn preset(&self) -> Option<usize> {
        LIGHT_PRESETS
            .iter()
            .position(|p| (p.2 - self.tau).abs() < 0.005 && p.3 == self.blur && (p.4 - self.limit).abs() < 0.01 && p.5 == self.skip_flashes)
    }

    pub fn apply_preset(&mut self, i: usize) {
        let p = LIGHT_PRESETS[i];
        (self.tau, self.blur, self.limit, self.skip_flashes) = (p.2, p.3, p.4, p.5);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fill {
    /// mostra a imagem inteira
    Fit,
    /// corta os lados até 1,90:1
    Imax,
    /// corta o que for preciso para encher a tela
    Cover,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct PictureCfg {
    pub adjust: bool,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub gamma: f32,
    pub hue: f32,
    pub fill: Fill,
    pub zoom: f32,
    pub radius: f32,
}

impl Default for PictureCfg {
    fn default() -> Self {
        PictureCfg { adjust: false, brightness: 1.0, contrast: 1.0, saturation: 1.0, gamma: 1.0, hue: 0.0, fill: Fill::Fit, zoom: 1.0, radius: 12.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AudioCfg {
    pub max_volume: i32,
    pub volume_step: i32,
    pub eq: bool,
    pub preamp: f32,
    pub bands: [f32; 10],
    /// aproxima as falas baixas das explosões
    pub night: bool,
    /// línguas preferidas, na ordem (códigos separados por vírgula)
    pub language: String,
}

impl Default for AudioCfg {
    fn default() -> Self {
        AudioCfg { max_volume: 150, volume_step: 5, eq: false, preamp: 0.0, bands: [0.0; 10], night: false, language: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct SubsCfg {
    pub custom: bool,
    /// porcentagem do tamanho normal
    pub scale: i32,
    pub color: [u8; 3],
    pub bold: bool,
    /// 0 sem contorno, 2 fino, 4 normal, 6 grosso
    pub outline: i32,
    pub background: f32,
    /// sobe a legenda (fração da altura do vídeo)
    pub raise: f32,
    pub language: String,
}

impl Default for SubsCfg {
    fn default() -> Self {
        SubsCfg { custom: false, scale: 100, color: [255, 255, 255], bold: false, outline: 4, background: 0.0, raise: 0.0, language: "por,pt,pob,pt-BR,eng,en".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AtEnd {
    Next,
    Stay,
    Repeat,
    Close,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wheel {
    Volume,
    Seek,
    Nothing,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct PlayCfg {
    pub resume: bool,
    pub at_end: AtEnd,
    pub next_wait: u32,
    pub speed: f32,
    /// pulos em segundos: pequeno, normal, grande
    pub jumps: [u32; 3],
    pub start_fullscreen: bool,
    pub click_pauses: bool,
    pub wheel: Wheel,
    pub pause_unfocused: bool,
}

impl Default for PlayCfg {
    fn default() -> Self {
        PlayCfg {
            resume: true,
            at_end: AtEnd::Next,
            next_wait: 6,
            speed: 1.0,
            jumps: [3, 10, 60],
            start_fullscreen: false,
            click_pauses: true,
            wheel: Wheel::Volume,
            pause_unfocused: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct LookCfg {
    pub accent: [u8; 3],
    pub background: [u8; 3],
    pub hide_after: f32,
    pub scale: f32,
    pub on_top: bool,
    pub show_title: bool,
    pub show_remaining: bool,
    pub notices: bool,
}

impl Default for LookCfg {
    fn default() -> Self {
        LookCfg { accent: [232, 163, 61], background: [8, 8, 10], hide_after: 2.6, scale: 1.0, on_top: false, show_title: true, show_remaining: false, notices: true }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub volume: i32,
    pub muted: bool,
    /// força da luz: 0 = desligada, 0.45 suave, 0.75 médio, 1.0 forte
    pub ambient: f32,
    pub light: LightCfg,
    pub picture: PictureCfg,
    pub audio: AudioCfg,
    pub subs: SubsCfg,
    pub play: PlayCfg,
    pub look: LookCfg,
    /// atalhos trocados pelo usuário: ação -> teclas
    pub keys: HashMap<String, Vec<String>>,
    /// "janela" = o VLC desenha direto (fluido, como o VLC); "compativel" = o app desenha os quadros
    pub video_mode: String,
    pub positions: HashMap<String, i64>,
    /// ordem de chegada das posições, para esquecer as mais antigas
    pub order: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            volume: 100,
            muted: false,
            ambient: 0.75,
            light: LightCfg::default(),
            picture: PictureCfg::default(),
            audio: AudioCfg::default(),
            subs: SubsCfg::default(),
            play: PlayCfg::default(),
            look: LookCfg::default(),
            keys: HashMap::new(),
            video_mode: "janela".into(),
            positions: HashMap::new(),
            order: Vec::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("Lampiao")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(dir().join("ajustes.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = d.join("ajustes.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, d.join("ajustes.json"));
            }
        }
    }

    pub fn remember(&mut self, key: &str, ms: i64) {
        self.order.retain(|k| k != key);
        self.order.push(key.to_string());
        self.positions.insert(key.to_string(), ms);
        while self.order.len() > 400 {
            let old = self.order.remove(0);
            self.positions.remove(&old);
        }
    }

    pub fn forget(&mut self, key: &str) {
        self.order.retain(|k| k != key);
        self.positions.remove(key);
    }
}
