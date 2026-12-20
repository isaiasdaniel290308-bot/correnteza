#![allow(unsafe_op_in_unsafe_fn)]
//! Desenho do vídeo na placa de vídeo. O VLC entrega o quadro no formato
//! do decodificador (YUV); aqui o shader converte para RGB, redimensiona,
//! converte HDR para SDR e arredonda os cantos, tudo na GPU.

use eframe::glow::{self, HasContext};

use crate::vlc::{Fourcc, VideoFrame};

pub struct VideoGl {
    program: glow::Program,
    vao: glow::VertexArray,
    tex: [glow::Texture; 3],
    sizes: [(i32, i32); 3],
    fourcc: Option<Fourcc>,
    pub width: usize,
    pub height: usize,
    pub has_frame: bool,
}

const VS: &str = r#"
out vec2 v_uv;
void main() {
    // triângulo cobrindo a área inteira (sem buffers)
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = vec2(p.x, 1.0 - p.y);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FS: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform sampler2D t0;
uniform sampler2D t1;
uniform sampler2D t2;
uniform int u_layout;      // 0 = semi-planar (NV12/P010), 1 = planar (I420/I0AL)
uniform float u_scale;     // multiplica a amostra (I0AL guarda 10 bits nos bits baixos)
uniform float u_ybits;     // 8 ou 10: faixa limitada (16-235) na escala certa
uniform mat3 u_matrix;     // YCbCr -> RGB
uniform int u_hdr;         // 1 = PQ/BT.2020, converte para SDR
uniform vec2 u_size;       // tamanho da área em pixels
uniform float u_radius;    // raio dos cantos em pixels
uniform float u_fade;      // transparência geral (0..1)

vec3 pq_to_linear(vec3 e) {
    const float m1 = 0.1593017578125;
    const float m2 = 78.84375;
    const float c1 = 0.8359375;
    const float c2 = 18.8515625;
    const float c3 = 18.6875;
    vec3 ep = pow(max(e, 0.0), vec3(1.0 / m2));
    vec3 n = max(ep - c1, 0.0) / (c2 - c3 * ep);
    return pow(n, vec3(1.0 / m1)) * 10000.0; // nits
}

vec3 tonemap(vec3 nits) {
    // Hable (filmic), com o branco em ~1000 nits e 203 nits como branco de referência
    vec3 x = nits / 203.0 * 1.4;
    const float A = 0.15, B = 0.50, C = 0.10, D = 0.20, E = 0.02, F = 0.30;
    vec3 h = ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - E / F;
    float w = 1000.0 / 203.0 * 1.4;
    float hw = ((w * (A * w + C * B) + D * E) / (w * (A * w + B) + D * F)) - E / F;
    return clamp(h / hw, 0.0, 1.0);
}

void main() {
    float y;
    vec2 uv;
    if (u_layout == 2) {
        vec3 c = texture(t0, v_uv).rgb;
        vec2 px2 = v_uv * u_size;
        vec2 q2 = abs(px2 - u_size * 0.5) - (u_size * 0.5 - vec2(u_radius));
        float a2 = clamp(0.5 - (length(max(q2, 0.0)) - u_radius), 0.0, 1.0) * u_fade;
        frag = vec4(c * a2, a2);
        return;
    }
    if (u_layout == 0) {
        y = texture(t0, v_uv).r * u_scale;
        uv = texture(t1, v_uv).rg * u_scale;
    } else {
        y = texture(t0, v_uv).r * u_scale;
        uv = vec2(texture(t1, v_uv).r, texture(t2, v_uv).r) * u_scale;
    }
    // faixa limitada de TV
    float yo = 16.0 / 255.0, ys = 255.0 / 219.0, cs = 255.0 / 224.0;
    vec3 ycc = vec3((y - yo) * ys, (uv.x - 0.5) * cs, (uv.y - 0.5) * cs);
    vec3 rgb = u_matrix * ycc;
    if (u_hdr == 1) {
        vec3 lin = pq_to_linear(clamp(rgb, 0.0, 1.0));
        // BT.2020 -> BT.709
        mat3 m = mat3(1.6605, -0.1246, -0.0182,
                      -0.5876, 1.1329, -0.1006,
                      -0.0728, -0.0083, 1.1187);
        lin = max(m * lin, 0.0);
        vec3 sdr = tonemap(lin);
        rgb = pow(sdr, vec3(1.0 / 2.2));
    }
    rgb = clamp(rgb, 0.0, 1.0);

    // cantos arredondados
    vec2 px = v_uv * u_size;
    vec2 q = abs(px - u_size * 0.5) - (u_size * 0.5 - vec2(u_radius));
    float d = length(max(q, 0.0)) - u_radius;
    float a = clamp(0.5 - d, 0.0, 1.0) * u_fade;
    frag = vec4(rgb * a, a);
}
"#;

unsafe fn compile(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::Shader, String> {
    let s = gl.create_shader(kind)?;
    gl.shader_source(s, &format!("#version 140\n{}", src));
    gl.compile_shader(s);
    if !gl.get_shader_compile_status(s) {
        return Err(gl.get_shader_info_log(s));
    }
    Ok(s)
}

impl VideoGl {
    pub fn new(gl: &glow::Context) -> Result<VideoGl, String> {
        unsafe {
            let program = gl.create_program()?;
            let vs = compile(gl, glow::VERTEX_SHADER, VS)?;
            let fs = compile(gl, glow::FRAGMENT_SHADER, FS)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            let vao = gl.create_vertex_array()?;
            let mut tex = Vec::new();
            for _ in 0..3 {
                let t = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                tex.push(t);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(VideoGl {
                program,
                vao,
                tex: [tex[0], tex[1], tex[2]],
                sizes: [(0, 0); 3],
                fourcc: None,
                width: 0,
                height: 0,
                has_frame: false,
            })
        }
    }

    /// Envia os planos do quadro para as texturas
    pub fn upload(&mut self, gl: &glow::Context, f: &VideoFrame) {
        unsafe {
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            for i in 0..f.layout.planes {
                let (w, h) = (f.layout.plane_w[i] as i32, f.layout.plane_h[i] as i32);
                let bpp = f.layout.bytes_per_sample;
                let comps = if f.layout.fourcc == Fourcc::Rgba { 4 } else if f.layout.semi_planar && i == 1 { 2 } else { 1 };
                let (internal, format, ty) = match (comps, bpp) {
                    (4, _) => (glow::RGBA8, glow::RGBA, glow::UNSIGNED_BYTE),
                    (1, 1) => (glow::R8, glow::RED, glow::UNSIGNED_BYTE),
                    (2, 1) => (glow::RG8, glow::RG, glow::UNSIGNED_BYTE),
                    (1, _) => (glow::R16, glow::RED, glow::UNSIGNED_SHORT),
                    (_, _) => (glow::RG16, glow::RG, glow::UNSIGNED_SHORT),
                };
                gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, (f.layout.pitch[i] / (bpp * comps)) as i32);
                let off = f.layout.offset[i];
                let len = f.layout.pitch[i] * f.layout.plane_h[i];
                let data = &f.data[off..off + len];
                gl.bind_texture(glow::TEXTURE_2D, Some(self.tex[i]));
                if self.sizes[i] != (w, h) || self.fourcc != Some(f.layout.fourcc) {
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        internal as i32,
                        w,
                        h,
                        0,
                        format,
                        ty,
                        glow::PixelUnpackData::Slice(Some(data)),
                    );
                    self.sizes[i] = (w, h);
                } else {
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        0,
                        w,
                        h,
                        format,
                        ty,
                        glow::PixelUnpackData::Slice(Some(data)),
                    );
                }
            }
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        self.fourcc = Some(f.layout.fourcc);
        self.width = f.layout.width;
        self.height = f.layout.height;
        self.has_frame = true;
    }

    pub fn draw(&self, gl: &glow::Context, size_px: [f32; 2], radius_px: f32, hdr: bool) {
        let Some(fourcc) = self.fourcc else { return };
        if !self.has_frame {
            return;
        }
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            for (i, name) in ["t0", "t1", "t2"].iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.tex[i]));
                let loc = gl.get_uniform_location(self.program, name);
                gl.uniform_1_i32(loc.as_ref(), i as i32);
            }
            let u = |n: &str| gl.get_uniform_location(self.program, n);
            let layout = match fourcc {
                Fourcc::Rgba => 2,
                Fourcc::I420 | Fourcc::I0AL => 1,
                _ => 0,
            };
            gl.uniform_1_i32(u("u_layout").as_ref(), layout);
            let scale = if fourcc == Fourcc::I0AL { 65535.0 / 1023.0 } else { 1.0 };
            gl.uniform_1_f32(u("u_scale").as_ref(), scale);
            gl.uniform_1_f32(u("u_ybits").as_ref(), if fourcc.is_10bit() { 10.0 } else { 8.0 });
            // matriz pela resolução: SD = BT.601, HD = BT.709, UHD/HDR = BT.2020
            let m: [f32; 9] = if hdr || self.height >= 2000 {
                [1.0, 1.0, 1.0, 0.0, -0.16455, 1.8814, 1.4746, -0.57135, 0.0]
            } else if self.height >= 600 || self.width >= 1000 {
                [1.0, 1.0, 1.0, 0.0, -0.18732, 1.8556, 1.5748, -0.46812, 0.0]
            } else {
                [1.0, 1.0, 1.0, 0.0, -0.34414, 1.772, 1.402, -0.71414, 0.0]
            };
            gl.uniform_matrix_3_f32_slice(u("u_matrix").as_ref(), false, &m);
            gl.uniform_1_i32(u("u_hdr").as_ref(), hdr as i32);
            gl.uniform_2_f32(u("u_size").as_ref(), size_px[0], size_px[1]);
            gl.uniform_1_f32(u("u_radius").as_ref(), radius_px.max(0.001));
            gl.uniform_1_f32(u("u_fade").as_ref(), 1.0);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
        }
    }
}
