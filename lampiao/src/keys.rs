//! Ações do player e os atalhos de cada uma (o usuário pode trocar nos ajustes).

use std::collections::HashMap;

use eframe::egui::{Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    PlayPause,
    Forward,
    Back,
    ForwardSmall,
    BackSmall,
    ForwardBig,
    BackBig,
    Start,
    Frame,
    Next,
    Prev,
    VolumeUp,
    VolumeDown,
    Mute,
    CycleAudio,
    AudioEarlier,
    AudioLater,
    CycleSubs,
    SubsEarlier,
    SubsLater,
    Ambient,
    LightPreset,
    FillMode,
    Fullscreen,
    Faster,
    Slower,
    NormalSpeed,
    Open,
    Settings,
}

/// (ação, nome nos ajustes, teclas de fábrica)
pub const ACTIONS: &[(Action, &str, &[&str])] = &[
    (Action::PlayPause, "Tocar / pausar", &["Space", "K"]),
    (Action::Forward, "Avançar", &["Right"]),
    (Action::Back, "Voltar", &["Left"]),
    (Action::ForwardSmall, "Avançar pouco", &["Shift+Right"]),
    (Action::BackSmall, "Voltar pouco", &["Shift+Left"]),
    (Action::ForwardBig, "Avançar muito", &["Ctrl+Right"]),
    (Action::BackBig, "Voltar muito", &["Ctrl+Left"]),
    (Action::Start, "Ir para o começo", &["Home"]),
    (Action::Frame, "Avançar um quadro", &["E"]),
    (Action::Next, "Próximo vídeo", &["N"]),
    (Action::Prev, "Vídeo anterior", &["P"]),
    (Action::VolumeUp, "Aumentar volume", &["Up"]),
    (Action::VolumeDown, "Diminuir volume", &["Down"]),
    (Action::Mute, "Mudo", &["M"]),
    (Action::CycleAudio, "Trocar áudio", &["B"]),
    (Action::AudioEarlier, "Adiantar áudio", &["J"]),
    (Action::AudioLater, "Atrasar áudio", &["L"]),
    (Action::CycleSubs, "Trocar legenda", &["V"]),
    (Action::SubsEarlier, "Adiantar legenda", &["G"]),
    (Action::SubsLater, "Atrasar legenda", &["H"]),
    (Action::Ambient, "Força do ambient light", &["A"]),
    (Action::LightPreset, "Modo do ambient light", &["Shift+A"]),
    (Action::FillMode, "Encaixe da imagem", &["Z"]),
    (Action::Fullscreen, "Tela cheia", &["F", "F11", "Alt+Enter"]),
    (Action::Faster, "Mais rápido", &["CloseBracket", "Plus", "Equals"]),
    (Action::Slower, "Mais devagar", &["OpenBracket", "Minus"]),
    (Action::NormalSpeed, "Velocidade normal", &["Backspace"]),
    (Action::Open, "Abrir arquivo", &["Ctrl+O"]),
    (Action::Settings, "Ajustes", &["Ctrl+Comma", "F2"]),
];

pub fn id(a: Action) -> String {
    format!("{:?}", a)
}

/// Texto guardado de uma combinação, ex.: "Ctrl+Right"
pub fn combo(key: Key, m: Modifiers) -> String {
    let mut s = String::new();
    if m.ctrl || m.command {
        s += "Ctrl+";
    }
    if m.alt {
        s += "Alt+";
    }
    if m.shift {
        s += "Shift+";
    }
    s + key.name()
}

/// Como a combinação aparece na tela
pub fn pretty(c: &str) -> String {
    let (mods, key) = match c.rsplit_once('+') {
        Some((m, k)) => (format!("{} + ", m.replace('+', " + ")), k),
        None => (String::new(), c),
    };
    let k = match key {
        "Space" => "Espaço",
        "Right" => "Seta direita",
        "Left" => "Seta esquerda",
        "Up" => "Seta cima",
        "Down" => "Seta baixo",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Minus" => "-",
        "Plus" => "+",
        "Equals" => "=",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backtick" => "`",
        "Backslash" => "\\",
        "Backspace" => "Apagar",
        k => k,
    };
    mods + k
}

pub fn of(a: Action, custom: &HashMap<String, Vec<String>>) -> Vec<String> {
    if let Some(v) = custom.get(&id(a)) {
        return v.clone();
    }
    ACTIONS.iter().find(|x| x.0 == a).map(|x| x.2.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
}

pub fn find(key: Key, m: Modifiers, custom: &HashMap<String, Vec<String>>) -> Option<Action> {
    let c = combo(key, m);
    let hit = |c: &str| ACTIONS.iter().map(|x| x.0).find(|&a| of(a, custom).iter().any(|k| k == c));
    // "+" e outros sinais chegam com Shift apertado em alguns teclados
    hit(&c).or_else(|| if m.shift && !m.ctrl && !m.alt && matches!(key, Key::Plus | Key::Equals | Key::Minus) { hit(key.name()) } else { None })
}

/// Troca o atalho da ação; se outra ação usava a mesma combinação, ela perde. Devolve o nome dela.
pub fn assign(a: Action, c: &str, custom: &mut HashMap<String, Vec<String>>) -> Option<&'static str> {
    let mut lost = None;
    for (other, label, _) in ACTIONS {
        if *other != a {
            let mut v = of(*other, custom);
            if v.iter().any(|k| k == c) {
                v.retain(|k| k != c);
                custom.insert(id(*other), v);
                lost = Some(*label);
            }
        }
    }
    custom.insert(id(a), vec![c.to_string()]);
    lost
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas_de_fabrica_existem_e_nao_se_repetem() {
        let mut seen = std::collections::HashSet::new();
        for (_, label, keys) in ACTIONS {
            for k in *keys {
                let name = k.rsplit('+').next().unwrap();
                let key = Key::from_name(name).unwrap_or_else(|| panic!("{} em {}", name, label));
                assert_eq!(key.name(), name, "{}", label);
                assert!(seen.insert(*k), "{} repetida", k);
            }
        }
    }

    #[test]
    fn trocar_tira_da_outra_acao() {
        let mut c = HashMap::new();
        assert_eq!(assign(Action::Mute, "N", &mut c), Some("Próximo vídeo"));
        assert_eq!(find(Key::N, Modifiers::NONE, &c), Some(Action::Mute));
        assert_eq!(find(Key::M, Modifiers::NONE, &c), None);
        assert_eq!(find(Key::ArrowRight, Modifiers::CTRL, &c), Some(Action::ForwardBig));
    }
}
