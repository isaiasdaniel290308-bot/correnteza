//! Luz do ambient light ao longo do tempo.
//!
//! As amostras do vídeo chegam poucas vezes por segundo. Em vez de trocar uma imagem por outra
//! (o que dava um salto a cada troca), a cor mostrada caminha até a amostra a cada quadro da
//! interface, por dois filtros em sequência: sem saltos e sem mudança brusca de velocidade.

use crate::config::LightCfg;
use crate::vlc::{AMB_H, AMB_W, downscale_rgba};

const N: usize = AMB_W * AMB_H;
type Grid = Vec<[f32; 3]>;

pub struct Light {
    /// últimas amostras: com o filtro ligado, um clarão que só aparece em uma delas é ignorado
    recent: Vec<Grid>,
    target: Grid,
    mid: Grid,
    shown: Grid,
    empty: bool,
}

impl Default for Light {
    fn default() -> Self {
        let z = vec![[0.0; 3]; N];
        Light { recent: Vec::new(), target: z.clone(), mid: z.clone(), shown: z, empty: true }
    }
}

impl Light {
    /// Vídeo novo: a primeira amostra acende a partir do preto
    pub fn reset(&mut self) {
        *self = Light::default();
    }

    pub fn has_light(&self) -> bool {
        !self.empty
    }

    /// Nova amostra RGBA AMB_W x AMB_H
    pub fn push(&mut self, rgba: &[u8], cfg: &LightCfg) {
        if rgba.len() != N * 4 {
            return;
        }
        if self.recent.len() == 3 {
            self.recent.remove(0);
        }
        self.recent.push(rgba.chunks_exact(4).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect());
        self.empty = false;
        self.retarget(cfg);
    }

    /// Refaz o alvo com a última amostra (também quando um ajuste muda com o vídeo pausado)
    pub fn retarget(&mut self, cfg: &LightCfg) {
        if cfg.fixed {
            self.target = vec![cfg.fixed_color.map(|v| v as f32 * cfg.brightness.min(1.0)); N];
            return;
        }
        let mut g: Grid = match self.recent.as_slice() {
            [] => return,
            [a, b, c] if cfg.skip_flashes => (0..N).map(|i| std::array::from_fn(|k| median(a[i][k], b[i][k], c[i][k]))).collect(),
            r => r[r.len() - 1].clone(),
        };
        if cfg.blur > 0 {
            blur(&mut g, AMB_W, AMB_H, cfg.blur, 3);
        }
        for c in g.iter_mut() {
            *c = tone(*c, cfg);
        }
        self.target = g;
    }

    /// Anda `dt` segundos. `tau` é o tempo de resposta de cada filtro. Devolve true enquanto muda.
    pub fn step(&mut self, dt: f32, tau: f32) -> bool {
        // janela parada por um tempo (minimizada) não pode virar um salto
        let k = 1.0 - (-dt.clamp(0.0, 0.1) / tau.max(0.001)).exp();
        let mut left = 0f32;
        for i in 0..N {
            for c in 0..3 {
                self.mid[i][c] += (self.target[i][c] - self.mid[i][c]) * k;
                self.shown[i][c] += (self.mid[i][c] - self.shown[i][c]) * k;
                left = left.max((self.target[i][c] - self.shown[i][c]).abs());
            }
        }
        left > 0.4
    }

    pub fn pixels(&self) -> impl Iterator<Item = [u8; 3]> + '_ {
        self.shown.iter().map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8))
    }
}

fn median(a: f32, b: f32, c: f32) -> f32 {
    a.max(b).min(a.min(b).max(c))
}

/// Cor da luz a partir da cor da cena
fn tone(c: [f32; 3], cfg: &LightCfg) -> [f32; 3] {
    const KNEE: f32 = 80.0;
    let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    if l < 0.5 {
        return c;
    }
    let mut out = ((l - 96.0) * cfg.contrast + 96.0).max(0.0);
    if out > KNEE {
        out = KNEE + (out - KNEE) * (1.0 - 0.9 * cfg.limit);
    }
    let gain = out * cfg.brightness / l;
    c.map(|v| ((l + (v - l) * cfg.saturation) * gain).clamp(0.0, 255.0))
}

/// Parte da área lida coberta por controles do app: x0, y0, x1, y1 em fração (0 a 1)
pub type Cover = [f32; 4];

/// Células cobertas pelos controles copiam a célula livre mais próxima,
/// senão abrir um menu mudaria a luz.
pub fn uncover(amb: &mut [u8], covers: &[Cover]) {
    if covers.is_empty() {
        return;
    }
    let hidden = |x: usize, y: usize| {
        let (x0, x1) = (x as f32 / AMB_W as f32, (x + 1) as f32 / AMB_W as f32);
        let (y0, y1) = (y as f32 / AMB_H as f32, (y + 1) as f32 / AMB_H as f32);
        covers.iter().any(|c| c[0] < x1 && c[2] > x0 && c[1] < y1 && c[3] > y0)
    };
    let free: Vec<(usize, usize)> = (0..N).map(|i| (i % AMB_W, i / AMB_W)).filter(|&(x, y)| !hidden(x, y)).collect();
    if free.is_empty() {
        return;
    }
    let src = amb.to_vec();
    for i in 0..N {
        let (x, y) = (i % AMB_W, i / AMB_W);
        if hidden(x, y) {
            let &(fx, fy) = free.iter().min_by_key(|f| f.0.abs_diff(x).pow(2) + f.1.abs_diff(y).pow(2)).unwrap();
            let o = (fy * AMB_W + fx) * 4;
            amb[i * 4..i * 4 + 4].copy_from_slice(&src[o..o + 4]);
        }
    }
}

/// Reduz a miniatura para AMB_W x AMB_H sem deixar a legenda entrar na luz.
pub fn sample(px: &[u8], w: usize, h: usize, skip_subs: bool) -> Vec<u8> {
    let mut out = downscale_rgba(px, w, h, w * 4);
    if !skip_subs || w < AMB_W * 2 || h < AMB_H * 2 {
        return out;
    }
    // onde a legenda costuma ficar: usa só os tons médios para baixo de uma área maior que as letras.
    // Vale sempre, com ou sem legenda na tela, senão a própria regra faria a luz mudar.
    let mut v: Vec<(u32, [u8; 3])> = Vec::new();
    for by in AMB_H * 2 / 3..AMB_H {
        for bx in AMB_W / 10..AMB_W - AMB_W / 10 {
            v.clear();
            let (x0, x1) = (bx.saturating_sub(1) * w / AMB_W, ((bx + 2) * w / AMB_W).min(w));
            let (y0, y1) = (by.saturating_sub(1) * h / AMB_H, ((by + 2) * h / AMB_H).min(h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) * 4;
                    let c = [px[i], px[i + 1], px[i + 2]];
                    v.push((c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114, c));
                }
            }
            v.sort_unstable_by_key(|p| p.0);
            let part = &v[v.len() / 5..(v.len() * 3 / 5).max(v.len() / 5 + 1)];
            let o = (by * AMB_W + bx) * 4;
            for k in 0..3 {
                out[o + k] = (part.iter().map(|p| p.1[k] as u32).sum::<u32>() / part.len() as u32) as u8;
            }
        }
    }
    out
}

/// Desfoque em caixa (3 passadas ~ gaussiano) na miniatura, com borda presa
fn blur(px: &mut [[f32; 3]], w: usize, h: usize, r: usize, passes: usize) {
    let mut tmp = vec![[0f32; 3]; w * h];
    for _ in 0..passes {
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0f32; 3];
                for k in 0..=2 * r {
                    let xx = (x as isize + k as isize - r as isize).clamp(0, w as isize - 1) as usize;
                    let p = px[y * w + xx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                let n = (2 * r + 1) as f32;
                tmp[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0f32; 3];
                for k in 0..=2 * r {
                    let yy = (y as isize + k as isize - r as isize).clamp(0, h as isize - 1) as usize;
                    let p = tmp[yy * w + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                let n = (2 * r + 1) as f32;
                px[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(v: u8) -> Vec<u8> {
        vec![v; N * 4]
    }

    /// Roda 30 quadros por segundo com `rate` amostras por segundo; devolve a luz em cada quadro
    fn run(preset: usize, rate: f32, secs: f32, scene: impl Fn(f32) -> u8) -> Vec<f32> {
        let mut l = Light::default();
        let mut cfg = LightCfg::default();
        cfg.apply_preset(preset);
        let every = 1.0 / rate;
        let (mut next, mut out) = (0.0, Vec::new());
        for f in 0..(secs * 30.0) as usize {
            let t = f as f32 / 30.0;
            if t >= next {
                l.push(&flat(scene(t)), &cfg);
                next += every;
            }
            l.step(1.0 / 30.0, cfg.tau);
            out.push(l.shown[N / 2][0]);
        }
        out
    }

    fn jump(v: &[f32]) -> f32 {
        v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn cena_parada_fica_parada() {
        let v = run(2, 5.0, 20.0, |_| 120);
        assert!(jump(&v[360..]) < 0.01);
    }

    #[test]
    fn corte_de_cena_nao_salta() {
        let v = run(2, 5.0, 20.0, |t| if t < 10.0 { 20 } else { 200 });
        assert!(jump(&v[240..]) < 2.5, "{}", jump(&v[240..]));
        assert!(v[300..].windows(2).all(|w| w[1] >= w[0] - 0.001), "não pode passar do ponto e voltar");
        assert!(v[599] > 110.0);
    }

    #[test]
    fn clarao_rapido_nao_aparece() {
        let v = run(2, 5.0, 20.0, |t| if (10.0..10.2).contains(&t) { 255 } else { 30 });
        let (a, b) = v[270..].iter().fold((255f32, 0f32), |(a, b), &x| (a.min(x), b.max(x)));
        assert!(b - a < 1.0, "{}", b - a);
    }

    #[test]
    fn legenda_nao_muda_a_luz() {
        let (w, h) = (256usize, 144usize);
        let base: Vec<u8> = (0..w * h).flat_map(|_| [60, 50, 40, 255]).collect();
        let mut sub = base.clone();
        // letras: traços de 1 px a cada 3, numa linha de 8 px de altura
        for y in 120..128 {
            for x in (60..196).step_by(3) {
                sub[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(255);
            }
        }
        assert_eq!(sample(&base, w, h, true), sample(&sub, w, h, true));
    }

    #[test]
    fn instantaneo_acompanha_o_corte_e_nao_pulsa() {
        let v = run(0, 30.0, 4.0, |t| if t < 2.0 { 20 } else { 200 });
        assert!(jump(&v[30..59]) < 0.01, "parada");
        // 0,2 s depois do corte já chegou
        assert!(v[66] > v[119] * 0.95, "{} de {}", v[66], v[119]);
        assert!(v[60..].windows(2).all(|w| w[1] >= w[0] - 0.01));
    }

    #[test]
    fn menu_aberto_nao_muda_a_luz() {
        let mut a = flat(90);
        for y in 0..AMB_H {
            for x in 24..AMB_W {
                a[(y * AMB_W + x) * 4..(y * AMB_W + x) * 4 + 3].fill(12);
            }
        }
        uncover(&mut a, &[[0.75, 0.0, 1.0, 1.0]]);
        assert!(a.iter().all(|&v| v == 90));
    }
}
