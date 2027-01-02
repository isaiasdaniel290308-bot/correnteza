//! Ícones desenhados com linhas (sem fonte de ícones)

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Back10,
    Fwd10,
    Volume,
    VolumeLow,
    Mute,
    Subs,
    Audio,
    Glow,
    Speed,
    Fullscreen,
    Windowed,
    Open,
    Close,
    List,
    Settings,
}

/// Desenha o ícone dentro de `r` (pensado para 24x24, escala junto)
pub fn paint(p: &Painter, r: Rect, icon: Icon, color: Color32) {
    let s = r.width().min(r.height()) / 24.0;
    let c = r.center();
    let at = |x: f32, y: f32| -> Pos2 { pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s) };
    let st = Stroke::new(1.8 * s, color);
    let line = |a: (f32, f32), b: (f32, f32)| p.line_segment([at(a.0, a.1), at(b.0, b.1)], st);
    let poly = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), st));
    };
    let fill = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(pts.iter().map(|q| at(q.0, q.1)).collect(), color, Stroke::NONE));
    };
    let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| {
        let n = 18;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                at(cx + rad * a.cos(), cy + rad * a.sin())
            })
            .collect();
        p.add(Shape::line(pts, st));
    };
    let speaker = || fill(&[(4.0, 9.5), (8.0, 9.5), (12.5, 5.5), (12.5, 18.5), (8.0, 14.5), (4.0, 14.5)]);

    match icon {
        Icon::Settings => {
            // dois controles deslizantes
            for (y, x) in [(8.0, 15.0), (16.0, 9.0)] {
                line((4.0, y), (20.0, y));
                p.circle_filled(at(x, y), 3.2 * s, color);
            }
        }
        Icon::Play => fill(&[(7.5, 5.0), (19.0, 12.0), (7.5, 19.0)]),
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(at(7.0, 5.5), at(10.5, 18.5)), 1.0 * s, color);
            p.rect_filled(Rect::from_min_max(at(13.5, 5.5), at(17.0, 18.5)), 1.0 * s, color);
        }
        Icon::Prev => {
            fill(&[(17.5, 6.0), (8.5, 12.0), (17.5, 18.0)]);
            p.rect_filled(Rect::from_min_max(at(6.0, 6.0), at(8.0, 18.0)), 0.5 * s, color);
        }
        Icon::Next => {
            fill(&[(6.5, 6.0), (15.5, 12.0), (6.5, 18.0)]);
            p.rect_filled(Rect::from_min_max(at(16.0, 6.0), at(18.0, 18.0)), 0.5 * s, color);
        }
        Icon::Back10 | Icon::Fwd10 => {
            let back = icon == Icon::Back10;
            let (a0, a1) = if back { (-2.2_f32, 2.9_f32) } else { (-0.95_f32, 4.15_f32) };
            arc(12.0, 12.5, 7.5, a0, a1);
            // ponta da seta
            let (x, y) = if back { (5.6, 8.4) } else { (18.4, 8.4) };
            let dir = if back { 1.0 } else { -1.0 };
            line((x, y), (x, y - 3.6));
            line((x, y), (x + dir * 3.6, y));
            p.text(
                at(12.0, 12.8),
                eframe::egui::Align2::CENTER_CENTER,
                "10",
                eframe::egui::FontId::proportional(7.0 * s),
                color,
            );
        }
        Icon::Volume | Icon::VolumeLow | Icon::Mute => {
            speaker();
            match icon {
                Icon::Mute => {
                    line((15.5, 9.5), (20.5, 14.5));
                    line((20.5, 9.5), (15.5, 14.5));
                }
                Icon::VolumeLow => arc(12.5, 12.0, 4.0, -0.9, 0.9),
                _ => {
                    arc(12.5, 12.0, 4.0, -0.9, 0.9);
                    arc(12.5, 12.0, 7.5, -0.85, 0.85);
                }
            }
        }
        Icon::Subs => {
            p.rect_stroke(
                Rect::from_min_max(at(3.5, 6.0), at(20.5, 18.0)),
                2.0 * s,
                st,
                eframe::egui::StrokeKind::Middle,
            );
            line((7.0, 12.0), (11.0, 12.0));
            line((13.0, 12.0), (17.0, 12.0));
            line((7.0, 15.0), (14.0, 15.0));
            line((15.5, 15.0), (17.0, 15.0));
        }
        Icon::Audio => {
            for (i, h) in [4.0, 9.0, 13.0, 7.0, 10.0, 5.0].iter().enumerate() {
                let x = 5.0 + i as f32 * 2.8;
                line((x, 12.0 - h / 2.0), (x, 12.0 + h / 2.0));
            }
        }
        Icon::Glow => {
            p.circle_stroke(at(12.0, 12.0), 3.6 * s, st);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (x0, y0) = (12.0 + 6.2 * a.cos(), 12.0 + 6.2 * a.sin());
                let (x1, y1) = (12.0 + 8.6 * a.cos(), 12.0 + 8.6 * a.sin());
                line((x0, y0), (x1, y1));
            }
        }
        Icon::Speed => {
            arc(12.0, 14.0, 8.0, std::f32::consts::PI * 1.05, std::f32::consts::PI * 1.95);
            line((12.0, 14.0), (16.0, 9.5));
            p.circle_filled(at(12.0, 14.0), 1.4 * s, color);
        }
        Icon::Fullscreen => {
            poly(&[(4.5, 9.0), (4.5, 4.5), (9.0, 4.5)]);
            poly(&[(15.0, 4.5), (19.5, 4.5), (19.5, 9.0)]);
            poly(&[(4.5, 15.0), (4.5, 19.5), (9.0, 19.5)]);
            poly(&[(15.0, 19.5), (19.5, 19.5), (19.5, 15.0)]);
        }
        Icon::Windowed => {
            poly(&[(9.0, 4.5), (9.0, 9.0), (4.5, 9.0)]);
            poly(&[(15.0, 4.5), (15.0, 9.0), (19.5, 9.0)]);
            poly(&[(4.5, 15.0), (9.0, 15.0), (9.0, 19.5)]);
            poly(&[(19.5, 15.0), (15.0, 15.0), (15.0, 19.5)]);
        }
        Icon::Open => {
            poly(&[(3.5, 18.5), (3.5, 6.0), (9.0, 6.0), (11.0, 8.0), (20.5, 8.0), (20.5, 18.5), (3.5, 18.5)]);
        }
        Icon::Close => {
            line((6.0, 6.0), (18.0, 18.0));
            line((18.0, 6.0), (6.0, 18.0));
        }
        Icon::List => {
            for y in [7.0, 12.0, 17.0] {
                line((9.0, y), (20.0, y));
                p.circle_filled(at(5.0, y), 1.2 * s, color);
            }
        }
    }
    let _ = vec2;
}
