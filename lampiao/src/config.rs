//! Ajustes e posições salvas (onde parou em cada vídeo)

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Velocidade da luz: tempo de resposta e nome no menu
pub const AMBIENT_SPEEDS: [(f32, &str); 3] = [(2.0, "muito calmo"), (0.9, "calmo"), (0.35, "rápido")];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub volume: i32,
    pub muted: bool,
    /// 0 = desligado, 0.45 suave, 0.75 médio, 1.0 forte
    pub ambient: f32,
    /// tempo de resposta do ambient light, em segundos (ver AMBIENT_SPEEDS)
    pub ambient_tau: f32,
    pub auto_next: bool,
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
            ambient_tau: 0.9,
            auto_next: true,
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
