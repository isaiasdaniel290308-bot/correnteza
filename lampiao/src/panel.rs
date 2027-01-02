//! Tela de ajustes: tudo que dá para controlar no Lampião, valendo na hora.

use eframe::egui::{self, pos2, vec2, Align, Color32, FontId, Id, Layout, Rect, RichText, Sense, Stroke, Ui};

use crate::config::{AtEnd, AudioCfg, Fill, LIGHT_PRESETS, LightCfg, LookCfg, PictureCfg, PlayCfg, Settings, SubsCfg, Wheel};
use crate::{accent, icons, keys, on_accent, with_alpha, App, DIM, FAINT, TEXT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Light,
    Picture,
    Sound,
    Subs,
    Play,
    Keys,
    Look,
}

impl Tab {
    pub const ALL: [Tab; 7] = [Tab::Light, Tab::Picture, Tab::Sound, Tab::Subs, Tab::Play, Tab::Keys, Tab::Look];

    fn name(self) -> &'static str {
        match self {
            Tab::Light => "Ambient light",
            Tab::Picture => "Imagem",
            Tab::Sound => "Som",
            Tab::Subs => "Legendas",
            Tab::Play => "Reprodução",
            Tab::Keys => "Atalhos",
            Tab::Look => "Aparência",
        }
    }
}

const LANGS: [(&str, &str); 7] = [
    ("", "Do arquivo"),
    ("por,pt,pob,pt-BR,eng,en", "Português"),
    ("eng,en", "Inglês"),
    ("jpn,ja,jp", "Japonês"),
    ("spa,es,eng", "Espanhol"),
    ("fre,fra,fr,eng", "Francês"),
    ("kor,ko,eng", "Coreano"),
];

/// Ganhos do equalizador (60 Hz a 16 kHz)
const EQ: [(&str, [f32; 10]); 6] = [
    ("Neutro", [0.0; 10]),
    ("Graves", [7.0, 6.0, 5.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vozes", [-3.0, -2.0, -1.0, 1.0, 4.0, 5.0, 4.0, 2.0, 0.0, -1.0]),
    ("Agudos", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 5.0, 6.0, 7.0]),
    ("Cinema", [5.0, 4.0, 2.0, 0.0, 1.0, 2.0, 2.0, 3.0, 3.0, 2.0]),
    ("Fone", [4.0, 3.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0, 4.0]),
];
const BANDS: [&str; 10] = ["60", "170", "310", "600", "1k", "3k", "6k", "12k", "14k", "16k"];

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(DIM)).wrap());
    ui.add_space(4.0);
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).size(14.0).color(TEXT).strong());
    ui.add_space(4.0);
}

/// Nome à esquerda, valor à direita, controle embaixo. Clicar no valor volta ao padrão.
fn slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, show: impl Fn(f32) -> String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let moved = (*v - default).abs() > 0.001;
            let text = RichText::new(show(*v)).size(13.0).color(if moved { accent() } else { DIM });
            let r = ui.add(egui::Label::new(text).sense(Sense::click()));
            if moved && r.on_hover_text(format!("Clique para voltar ao padrão ({})", show(default))).clicked() {
                *v = default;
            }
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    ui.add(egui::Slider::new(v, range).show_value(false));
    ui.add_space(6.0);
}

fn slider_i(ui: &mut Ui, label: &str, v: &mut i32, range: std::ops::RangeInclusive<i32>, default: i32, show: impl Fn(i32) -> String) {
    let mut f = *v as f32;
    slider(ui, label, &mut f, *range.start() as f32..=*range.end() as f32, default as f32, |x| show(x.round() as i32));
    *v = f.round() as i32;
}

fn toggle(ui: &mut Ui, label: &str, v: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if resp.clicked() {
        *v = !*v;
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *v, label));
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(r.expand2(vec2(6.0, 0.0)), 6.0, with_alpha(Color32::WHITE, 0.05));
    }
    p.text(r.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), TEXT);
    let t = ui.ctx().animate_bool_with_time(resp.id, *v, 0.12);
    let sw = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), vec2(34.0, 18.0));
    let p = ui.painter();
    p.rect_filled(sw, 9.0, if *v { accent() } else { Color32::from_rgb(60, 62, 68) });
    p.circle_filled(pos2(sw.left() + 9.0 + 16.0 * t, sw.center().y), 6.5, if *v { on_accent() } else { Color32::from_rgb(200, 198, 190) });
}

/// Opções lado a lado (quebram a linha quando não cabem)
fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, v: &mut T, opts: &[(T, &str)]) {
    if !label.is_empty() {
        ui.label(RichText::new(label).size(13.0));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (o, name) in opts {
            if pill(ui, name, *v == *o).clicked() {
                *v = *o;
            }
        }
    });
    ui.add_space(8.0);
}

fn pill(ui: &mut Ui, name: &str, on: bool) -> egui::Response {
    let text = RichText::new(name).size(13.0).color(if on { on_accent() } else { TEXT });
    let mut b = egui::Button::new(text).corner_radius(6.0).min_size(vec2(0.0, 28.0));
    if on {
        b = b.fill(accent()).stroke(Stroke::NONE);
    }
    ui.add(b)
}

fn color(ui: &mut Ui, label: &str, c: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.color_edit_button_srgb(c);
        });
    });
    ui.add_space(6.0);
}

fn language(ui: &mut Ui, label: &str, v: &mut String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let now = LANGS.iter().find(|l| l.0 == v).map(|l| l.1).unwrap_or("Outro");
            egui::ComboBox::from_id_salt(label).selected_text(now).show_ui(ui, |ui| {
                for (code, name) in LANGS {
                    if ui.selectable_label(v == code, name).clicked() {
                        *v = code.to_string();
                    }
                }
            });
        });
    });
    ui.add_space(6.0);
}

fn light(ui: &mut Ui, s: &mut Settings, measured: f32) {
    let d = LightCfg::default();
    section(ui, "Modo");
    let cur = s.light.preset();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (i, p) in LIGHT_PRESETS.iter().enumerate() {
            if pill(ui, p.0, cur == Some(i)).clicked() {
                s.light.apply_preset(i);
            }
        }
    });
    ui.add_space(4.0);
    hint(ui, &cur.map(|i| format!("{}: {}.", LIGHT_PRESETS[i].0, LIGHT_PRESETS[i].1)).unwrap_or_else(|| "Ajuste seu: nenhum modo pronto bate com os controles abaixo.".into()));

    section(ui, "Luz");
    slider(ui, "Força", &mut s.ambient, 0.0..=1.0, 0.75, |v| if v <= 0.0 { "desligada".into() } else { pct(v) });
    slider(ui, "Brilho", &mut s.light.brightness, 0.2..=2.0, d.brightness, pct);
    slider(ui, "Alcance", &mut s.light.reach, 0.02..=0.6, d.reach, pct);
    slider(ui, "Concentração na borda", &mut s.light.falloff, 0.4..=4.0, d.falloff, |v| format!("{:.1}", v).replace('.', ","));

    section(ui, "Movimento");
    slider(ui, "Tempo de resposta", &mut s.light.tau, 0.0..=3.0, d.tau, |v| if v < 0.005 { "imediato".into() } else { format!("{:.2} s", v).replace('.', ",") });
    slider(ui, "Leituras por segundo", &mut s.light.rate, 5.0..=60.0, d.rate, |v| format!("{:.0}", v));
    if measured > 0.5 {
        hint(ui, &format!("Saindo agora: {:.0} por segundo. Se o vídeo engasgar, diminua.", measured));
    }
    slider(ui, "Segurar cenas claras", &mut s.light.limit, 0.0..=1.0, d.limit, pct);
    toggle(ui, "Ignorar clarões muito rápidos", &mut s.light.skip_flashes);

    section(ui, "Cor");
    toggle(ui, "Usar uma cor fixa", &mut s.light.fixed);
    if s.light.fixed {
        color(ui, "Cor da luz", &mut s.light.fixed_color);
    } else {
        slider(ui, "Saturação", &mut s.light.saturation, 0.0..=3.0, d.saturation, pct);
        slider(ui, "Contraste", &mut s.light.contrast, 0.3..=2.0, d.contrast, pct);
        let mut b = s.light.blur as i32;
        slider_i(ui, "Desfoque", &mut b, 0..=6, d.blur as i32, |v| if v == 0 { "nenhum".into() } else { v.to_string() });
        s.light.blur = b as usize;
    }

    section(ui, "Espaço em volta do vídeo");
    slider(ui, "Em janela", &mut s.light.pad_window, 0.0..=0.25, d.pad_window, pct);
    slider(ui, "Em tela cheia", &mut s.light.pad_full, 0.0..=0.25, d.pad_full, pct);
    toggle(ui, "Usar o lugar das faixas pretas", &mut s.light.cut_bars);
    toggle(ui, "Não deixar a legenda mudar a luz", &mut s.light.skip_subs);
}

fn picture(ui: &mut Ui, s: &mut Settings, notice: &mut Option<String>) {
    let d = PictureCfg::default();
    let c = &mut s.picture;
    section(ui, "Encaixe");
    choice(ui, "", &mut c.fill, &[(Fill::Fit, "Imagem inteira"), (Fill::Imax, "IMAX 1,90:1"), (Fill::Cover, "Encher a tela")]);
    if c.fill != Fill::Fit {
        hint(ui, "Aumenta a imagem e corta o que sobra dos lados.");
    }
    slider(ui, "Zoom", &mut c.zoom, 1.0..=3.0, 1.0, pct);
    slider(ui, "Cantos arredondados", &mut c.radius, 0.0..=40.0, d.radius, |v| format!("{:.0} px", v));

    section(ui, "Cores");
    toggle(ui, "Ajustar as cores do vídeo", &mut c.adjust);
    if c.adjust {
        slider(ui, "Brilho", &mut c.brightness, 0.0..=2.0, 1.0, pct);
        slider(ui, "Contraste", &mut c.contrast, 0.0..=2.0, 1.0, pct);
        slider(ui, "Saturação", &mut c.saturation, 0.0..=3.0, 1.0, pct);
        slider(ui, "Gama", &mut c.gamma, 0.2..=3.0, 1.0, pct);
        slider(ui, "Matiz", &mut c.hue, -180.0..=180.0, 0.0, |v| format!("{:.0}°", v));
        hint(ui, "Em filmes 4K HDR isso pesa mais. Se engasgar, desligue.");
    }

    section(ui, "Como o vídeo é desenhado");
    let mut compat = s.video_mode == "compativel";
    let was = compat;
    choice(ui, "", &mut compat, &[(false, "Direto (recomendado)"), (true, "Compatível")]);
    if compat != was {
        s.video_mode = if compat { "compativel" } else { "janela" }.into();
        *notice = Some("Vale na próxima vez que abrir o Lampião".into());
    }
}

fn sound(ui: &mut Ui, app: &mut App) {
    section(ui, "Volume");
    let mut vol = app.settings.volume;
    slider_i(ui, "Volume", &mut vol, 0..=app.settings.audio.max_volume, 100, |v| format!("{}%", v));
    if vol != app.settings.volume {
        app.set_volume(vol);
    }
    let c = &mut app.settings.audio;
    slider_i(ui, "Volume máximo", &mut c.max_volume, 100..=200, 150, |v| format!("{}%", v));
    slider_i(ui, "Passo das setas e da roda", &mut c.volume_step, 1..=20, 5, |v| format!("{}%", v));
    toggle(ui, "Modo noite", &mut c.night);
    hint(ui, "Levanta as falas e segura as explosões.");
    language(ui, "Língua preferida", &mut c.language);

    section(ui, "Equalizador");
    toggle(ui, "Ligado", &mut c.eq);
    if c.eq {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (name, g) in EQ {
                if pill(ui, name, c.bands == g).clicked() {
                    c.bands = g;
                }
            }
        });
        ui.add_space(8.0);
        let w = ui.available_width() / 10.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().slider_width = 110.0;
            for (b, name) in c.bands.iter_mut().zip(BANDS) {
                ui.allocate_ui_with_layout(vec2(w, 150.0), Layout::top_down(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:+.0}", *b)).size(11.0).color(DIM));
                    ui.add(egui::Slider::new(b, -12.0..=12.0).vertical().show_value(false));
                    ui.label(RichText::new(name).size(11.0).color(DIM));
                });
            }
        });
        ui.add_space(6.0);
        slider(ui, "Ganho geral", &mut c.preamp, -12.0..=12.0, 0.0, |v| format!("{:+.0} dB", v));
    }

    section(ui, "Sincronia");
    let mut d = app.audio_delay as f32;
    slider(ui, "Atraso do áudio", &mut d, -2000.0..=2000.0, 0.0, |v| format!("{:+.0} ms", v));
    let d = (d / 10.0).round() as i64 * 10;
    if (d - app.audio_delay).abs() >= 10 {
        app.audio_delay = d;
        if let Some(p) = &app.player {
            p.set_audio_delay_ms(d);
        }
    }
}

fn subs(ui: &mut Ui, app: &mut App) {
    let d = SubsCfg::default();
    let c = &mut app.settings.subs;
    section(ui, "Estilo");
    toggle(ui, "Usar o meu estilo", &mut c.custom);
    if c.custom {
        slider_i(ui, "Tamanho", &mut c.scale, 50..=250, d.scale, |v| format!("{}%", v));
        slider(ui, "Subir a legenda", &mut c.raise, 0.0..=0.4, 0.0, pct);
        color(ui, "Cor", &mut c.color);
        toggle(ui, "Negrito", &mut c.bold);
        choice(ui, "Contorno", &mut c.outline, &[(0, "Sem"), (2, "Fino"), (4, "Normal"), (6, "Grosso")]);
        slider(ui, "Fundo escuro", &mut c.background, 0.0..=1.0, 0.0, pct);
        hint(ui, "O vídeo pisca por um instante ao aplicar. Legendas de anime (ASS) já vêm com estilo próprio e podem ignorar cor e contorno.");
    }
    language(ui, "Língua preferida", &mut c.language);

    section(ui, "Sincronia");
    let mut d = app.sub_delay as f32;
    slider(ui, "Atraso da legenda", &mut d, -10000.0..=10000.0, 0.0, |v| format!("{:+.0} ms", v));
    let d = (d / 50.0).round() as i64 * 50;
    if (d - app.sub_delay).abs() >= 50 {
        app.sub_delay = d;
        if let Some(p) = &app.player {
            p.set_sub_delay_ms(d);
        }
    }
    if app.opened && ui.button("Abrir arquivo de legenda…").clicked() {
        app.open_sub_dialog();
    }
}

fn play(ui: &mut Ui, app: &mut App) {
    let d = PlayCfg::default();
    section(ui, "Ao abrir");
    let c = &mut app.settings.play;
    toggle(ui, "Continuar de onde parei", &mut c.resume);
    toggle(ui, "Abrir em tela cheia", &mut c.start_fullscreen);
    let old = c.speed;
    slider(ui, "Velocidade inicial", &mut c.speed, 0.5..=2.0, 1.0, |v| format!("{:.2}×", v).replace('.', ","));
    c.speed = (c.speed * 20.0).round() / 20.0;
    if (old - c.speed).abs() > 0.01 {
        let v = c.speed;
        app.set_rate(v);
    }
    let c = &mut app.settings.play;

    section(ui, "Ao terminar");
    choice(ui, "", &mut c.at_end, &[(AtEnd::Next, "Próximo vídeo"), (AtEnd::Stay, "Parar"), (AtEnd::Repeat, "Repetir"), (AtEnd::Close, "Fechar no fim da lista")]);
    if matches!(c.at_end, AtEnd::Next | AtEnd::Close) {
        let mut w = c.next_wait as i32;
        slider_i(ui, "Espera antes do próximo", &mut w, 0..=30, d.next_wait as i32, |v| format!("{} s", v));
        c.next_wait = w as u32;
    }

    section(ui, "Pulos");
    for (i, (name, max)) in [("Pequeno", 15), ("Normal", 60), ("Grande", 300)].into_iter().enumerate() {
        let mut v = c.jumps[i] as i32;
        slider_i(ui, name, &mut v, 1..=max, d.jumps[i] as i32, |v| format!("{} s", v));
        c.jumps[i] = v as u32;
    }

    section(ui, "Mouse e janela");
    toggle(ui, "Clicar no vídeo pausa", &mut c.click_pauses);
    toggle(ui, "Pausar quando eu trocar de janela", &mut c.pause_unfocused);
    choice(ui, "Roda do mouse", &mut c.wheel, &[(Wheel::Volume, "Volume"), (Wheel::Seek, "Avançar e voltar"), (Wheel::Nothing, "Nada")]);
}

fn shortcuts(ui: &mut Ui, app: &mut App) {
    ui.add_space(10.0);
    hint(ui, "Clique num atalho e aperte a tecla nova. Esc cancela.");
    for (a, label, _) in keys::ACTIONS {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, *label, FontId::proportional(13.0), TEXT);
        let waiting = app.rebinding == Some(*a);
        let list = keys::of(*a, &app.settings.keys);
        let text = if waiting {
            "Aperte a tecla…".to_string()
        } else if list.is_empty() {
            "sem atalho".into()
        } else {
            list.iter().map(|k| keys::pretty(k)).collect::<Vec<_>>().join("  ou  ")
        };
        let custom = app.settings.keys.contains_key(&keys::id(*a));
        let col = if waiting { on_accent() } else if list.is_empty() { FAINT } else if custom { accent() } else { TEXT };
        let g = ui.painter().layout_no_wrap(text, FontId::proportional(12.5), col);
        let b = Rect::from_min_max(pos2(r.right() - g.size().x - 20.0, r.top() + 3.0), pos2(r.right(), r.bottom() - 3.0));
        let resp = ui.interact(b, Id::new(("key", label)), Sense::click());
        let fill = if waiting { accent() } else if resp.hovered() { Color32::from_rgb(58, 60, 66) } else { Color32::from_rgb(42, 44, 49) };
        ui.painter().rect_filled(b, 6.0, fill);
        ui.painter().galley(pos2(b.left() + 10.0, b.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() {
            app.rebinding = if waiting { None } else { Some(*a) };
        }
    }
}

fn look(ui: &mut Ui, s: &mut Settings) {
    let d = LookCfg::default();
    let c = &mut s.look;
    section(ui, "Cores");
    color(ui, "Destaque", &mut c.accent);
    ui.horizontal_wrapped(|ui| {
        for a in [[232, 163, 61], [217, 84, 77], [226, 120, 160], [150, 130, 235], [86, 156, 232], [72, 190, 170], [140, 190, 90], [225, 222, 215]] {
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            ui.painter().circle_filled(r.center(), 10.0, Color32::from_rgb(a[0], a[1], a[2]));
            if c.accent == a {
                ui.painter().circle_stroke(r.center(), 12.5, Stroke::new(1.5_f32, TEXT));
            }
            if resp.clicked() {
                c.accent = a;
            }
        }
    });
    ui.add_space(6.0);
    color(ui, "Fundo", &mut c.background);

    section(ui, "Controles");
    slider(ui, "Esconder depois de", &mut c.hide_after, 0.5..=10.0, d.hide_after, |v| format!("{:.1} s", v).replace('.', ","));
    slider(ui, "Tamanho da interface", &mut c.scale, 0.8..=1.6, 1.0, pct);
    toggle(ui, "Mostrar o nome do vídeo", &mut c.show_title);
    toggle(ui, "Mostrar o tempo que falta", &mut c.show_remaining);
    toggle(ui, "Mostrar avisos (volume, pulos…)", &mut c.notices);

    section(ui, "Janela");
    toggle(ui, "Sempre por cima das outras", &mut c.on_top);
}

fn restore(s: &mut Settings, tab: Tab) {
    match tab {
        Tab::Light => (s.ambient, s.light) = (Settings::default().ambient, LightCfg::default()),
        Tab::Picture => s.picture = PictureCfg::default(),
        Tab::Sound => s.audio = AudioCfg::default(),
        Tab::Subs => s.subs = SubsCfg::default(),
        Tab::Play => s.play = PlayCfg::default(),
        Tab::Keys => s.keys.clear(),
        Tab::Look => s.look = LookCfg::default(),
    }
}

impl App {
    pub fn draw_panel(&mut self, ctx: &egui::Context, full: Rect) {
        let Some(tab) = self.panel else {
            self.panel_rect = None;
            return;
        };
        let w = 530.0f32.min(full.width() - 24.0);
        let bottom = if self.opened { 84.0 } else { 16.0 };
        let rect = Rect::from_min_max(pos2(full.right() - w - 12.0, full.top() + 12.0), pos2(full.right() - 12.0, full.bottom() - bottom));
        self.panel_rect = Some(rect);
        self.chrome.push(rect);
        let mut notice = None;
        let measured = if self.native.is_some() { self.snap.lock().unwrap().measured } else { 0.0 };
        egui::Area::new(Id::new("panel")).fixed_pos(rect.min).order(egui::Order::Middle).show(ctx, |ui| {
            let (_, p) = ui.allocate_painter(rect.size(), Sense::click());
            p.rect_filled(rect, 12.0, Color32::from_rgb(24, 25, 28));
            p.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, Color32::from_rgb(46, 48, 54)), egui::StrokeKind::Inside);
            // ---- abas ----
            let rail = 138.0;
            p.line_segment([pos2(rect.left() + rail, rect.top()), pos2(rect.left() + rail, rect.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(38, 40, 45)));
            p.text(pos2(rect.left() + 18.0, rect.top() + 28.0), egui::Align2::LEFT_CENTER, "Ajustes", FontId::proportional(16.0), TEXT);
            for (i, t) in Tab::ALL.into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 52.0 + i as f32 * 36.0), vec2(rail - 16.0, 34.0));
                let resp = ui.interact(r, Id::new(("tab", i)), Sense::click());
                if t == tab || resp.hovered() {
                    p.rect_filled(r, 7.0, with_alpha(Color32::WHITE, if t == tab { 0.09 } else { 0.05 }));
                }
                p.text(r.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, t.name(), FontId::proportional(13.5), if t == tab { accent() } else { TEXT });
                if resp.clicked() {
                    self.panel = Some(t);
                    self.rebinding = None;
                }
            }
            let back = Rect::from_min_size(pos2(rect.left() + 8.0, rect.bottom() - 42.0), vec2(rail - 16.0, 32.0));
            let resp = ui.interact(back, Id::new("restore"), Sense::click());
            p.text(back.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, "Restaurar aba", FontId::proportional(12.5), if resp.hovered() { TEXT } else { DIM });
            if resp.on_hover_text("Volta só esta aba ao padrão").clicked() {
                restore(&mut self.settings, tab);
                notice = Some(format!("{}: padrão restaurado", tab.name()));
            }
            // ---- conteúdo ----
            let close = Rect::from_center_size(pos2(rect.right() - 24.0, rect.top() + 26.0), vec2(30.0, 30.0));
            let resp = ui.interact(close, Id::new("closepanel"), Sense::click());
            icons::paint(&p, close.shrink(5.0), icons::Icon::Close, if resp.hovered() { TEXT } else { DIM });
            if resp.clicked() {
                self.panel = None;
            }
            p.text(pos2(rect.left() + rail + 20.0, rect.top() + 28.0), egui::Align2::LEFT_CENTER, tab.name(), FontId::proportional(16.0), TEXT);
            let body = Rect::from_min_max(pos2(rect.left() + rail + 20.0, rect.top() + 50.0), pos2(rect.right() - 8.0, rect.bottom() - 10.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
            egui::ScrollArea::vertical().id_salt(tab.name()).auto_shrink([false, false]).show(&mut child, |ui| {
                ui.set_width(body.width() - 18.0);
                match tab {
                    Tab::Light => light(ui, &mut self.settings, measured),
                    Tab::Picture => picture(ui, &mut self.settings, &mut notice),
                    Tab::Sound => sound(ui, self),
                    Tab::Subs => subs(ui, self),
                    Tab::Play => play(ui, self),
                    Tab::Keys => shortcuts(ui, self),
                    Tab::Look => look(ui, &mut self.settings),
                }
                ui.add_space(16.0);
            });
        });
        if let Some(n) = notice {
            self.show_osd(n);
        }
    }
}
