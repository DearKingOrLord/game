//! Raw miniquad renderer: sky pass, chunk meshes in static GPU buffers, lighting, fog,
//! animated water and foliage.

use crate::blocks::tile;
use crate::mesher::{tile_uv, MeshData};
use crate::world::{CS, SECTIONS};
use macroquad::miniquad::*;
use macroquad::prelude::{Mat4, Vec3, Vec4};
use std::collections::HashMap;

const VERTEX: &str = r#"#version 100
precision highp float;
attribute vec3 in_pos;
attribute vec2 in_uv;
attribute vec4 in_color;

uniform highp mat4 mvp;
uniform highp vec4 cam;
uniform highp vec4 fog;
uniform highp vec4 params;
uniform highp vec4 ambient;

varying highp vec2 uv;
varying mediump vec3 col;
varying highp float fogf;
varying highp vec3 wpos;
varying mediump float flag;

void main() {
    vec3 p = in_pos;
    float f = in_color.g;
    float t = cam.w;
    if (f > 1.5 && f < 3.5 && (f < 2.5 || fract(p.y) > 0.5)) {
        // leaves and plants sway in the wind
        float ph = t * 1.6 + p.x * 0.7 + p.z * 0.53;
        p.x += sin(ph) * 0.045;
        p.z += cos(ph * 0.8) * 0.035;
    }
    if (f > 0.5 && f < 1.5 && fract(p.y) > 0.5) {
        // gentle waves on the water surface
        p.y += sin(t * 1.4 + p.x * 0.9 + p.z * 0.7) * 0.035 - 0.03;
    }
    gl_Position = mvp * vec4(p, 1.0);
    uv = in_uv;
    wpos = p;
    flag = f;
    float shade = in_color.r / 255.0;
    float sky = in_color.a / 255.0 * params.x;
    float blk = in_color.b / 255.0;
    vec3 torch = vec3(blk, blk * 0.82, blk * 0.62);
    vec3 light = ambient.rgb + max(vec3(sky * sky * 0.35 + sky * 0.65), torch) * (1.0 - ambient.r);
    if (f > 3.5) {
        light = vec3(1.05);
    }
    col = shade * light;
    float d = length(p.xz - cam.xz);
    fogf = clamp((d - params.y) / (params.z - params.y), 0.0, 1.0);
}"#;

const FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 uv;
varying mediump vec3 col;
varying highp float fogf;
varying highp vec3 wpos;
varying mediump float flag;

uniform sampler2D tex;
uniform highp vec4 cam;
uniform highp vec4 fog;
uniform highp vec4 params;
uniform highp vec4 water;
uniform highp vec4 lava;
uniform highp vec4 sky_top;
uniform highp vec4 sun;

void main() {
    vec2 u = uv;
    bool is_water = flag > 0.5 && flag < 1.5;
    if (is_water) {
        vec2 l = fract((uv - water.xy) / water.z * 0.999 + vec2(cam.w * 0.03, cam.w * 0.017));
        u = water.xy + l * water.z;
    } else if (flag > 3.5) {
        vec2 l = fract((uv - lava.xy) / lava.z * 0.999 + vec2(cam.w * 0.012, cam.w * 0.02));
        u = lava.xy + l * lava.z;
    }
    vec4 t = texture2D(tex, u);
    if (t.a < 0.1) discard;
    vec3 c = t.rgb * col;
    float a = t.a;
    if (is_water) {
        vec3 v = normalize(wpos - cam.xyz);
        float fres = pow(1.0 - abs(v.y), 4.0);
        vec3 refl = mix(sky_top.rgb, fog.rgb, fres);
        c = mix(c, refl, 0.2 + 0.55 * fres);
        a = mix(0.62, 0.94, fres);
        float spec = pow(max(dot(reflect(v, vec3(0.0, 1.0, 0.0)), sun.xyz), 0.0), 80.0);
        c += vec3(1.0, 0.92, 0.75) * spec * sun.w;
    }
    float lum = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(lum), c, 1.12);
    c = mix(c, fog.rgb, fogf);
    gl_FragColor = vec4(c, a);
}"#;

const SKY_VERTEX: &str = r#"#version 100
precision highp float;
attribute vec2 in_pos;
varying highp vec2 ndc;
void main() {
    ndc = in_pos;
    gl_Position = vec4(in_pos, 0.0, 1.0);
}"#;

const SKY_FRAGMENT: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying highp vec2 ndc;
uniform highp mat4 inv_vp;
uniform highp vec4 sun;
uniform highp vec4 top;
uniform highp vec4 horizon;
uniform highp vec4 params;

void main() {
    vec4 a = inv_vp * vec4(ndc, -1.0, 1.0);
    vec4 b = inv_vp * vec4(ndc, 1.0, 1.0);
    vec3 dir = normalize(b.xyz / b.w - a.xyz / a.w);
    float h = dir.y;
    vec3 c = mix(horizon.rgb, top.rgb, pow(clamp(h, 0.0, 1.0), 0.6));
    if (h < 0.0) {
        c = mix(horizon.rgb, horizon.rgb * 0.55, clamp(-h * 3.0, 0.0, 1.0));
    }
    if (params.z < 0.5) {
        float day = sun.w;
        float night = 1.0 - day;
        float sd = max(dot(dir, sun.xyz), 0.0);
        c += vec3(1.0, 0.72, 0.42) * pow(sd, 6.0) * 0.28 * (0.3 + 0.7 * day);
        c += vec3(1.0, 0.97, 0.85) * smoothstep(0.9988, 0.9993, sd) * 1.5;
        float md = max(dot(dir, -sun.xyz), 0.0);
        c += vec3(0.8, 0.85, 0.95) * smoothstep(0.9993, 0.9996, md) * (0.4 + 0.6 * night);
        c += vec3(0.5, 0.55, 0.7) * pow(md, 30.0) * 0.12 * night;
        if (night > 0.05 && h > 0.0) {
            vec3 q = floor(dir * 220.0);
            float hs = fract(sin(dot(q, vec3(12.9898, 78.233, 45.164))) * 43758.5453);
            float tw = 0.65 + 0.35 * sin(params.x * 3.0 + hs * 100.0);
            c += vec3(step(0.9972, hs) * night * clamp(h * 4.0, 0.0, 1.0) * tw);
        }
    }
    gl_FragColor = vec4(c, 1.0);
}"#;

#[repr(C)]
struct Uniforms {
    mvp: Mat4,
    cam: Vec4,
    fog: Vec4,
    params: Vec4,
    ambient: Vec4,
    water: Vec4,
    lava: Vec4,
    sky_top: Vec4,
    sun: Vec4,
}

#[repr(C)]
struct SkyUniforms {
    inv_vp: Mat4,
    sun: Vec4,
    top: Vec4,
    horizon: Vec4,
    params: Vec4,
}

struct GpuMesh {
    vb: BufferId,
    ib: BufferId,
    count: i32,
}

#[derive(Default)]
struct GpuSection {
    solid: Option<GpuMesh>,
    trans: Option<GpuMesh>,
}

pub struct Renderer {
    opaque: Pipeline,
    translucent: Pipeline,
    sky: Pipeline,
    sky_bindings: Bindings,
    atlas: TextureId,
    sections: HashMap<(i32, i32, i32), GpuSection>,
}

pub struct FrameParams {
    pub view_proj: Mat4,
    pub cam: Vec3,
    pub time: f32,
    /// horizon color, also used for fog
    pub fog_color: [f32; 3],
    pub sky_top: [f32; 3],
    pub ambient: [f32; 3],
    pub sun_dir: Vec3,
    pub daylight: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    /// true in the underworld: no sun, moon or stars
    pub underworld: bool,
}

fn upload(ctx: &mut dyn RenderingBackend, m: &MeshData) -> Option<GpuMesh> {
    if m.indices.is_empty() {
        return None;
    }
    let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&m.vertices));
    let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&m.indices));
    Some(GpuMesh { vb, ib, count: m.indices.len() as i32 })
}

fn free(ctx: &mut dyn RenderingBackend, m: Option<GpuMesh>) {
    if let Some(m) = m {
        ctx.delete_buffer(m.vb);
        ctx.delete_buffer(m.ib);
    }
}

fn tile_vec(t: u16) -> Vec4 {
    let (u, v, s) = tile_uv(t);
    Vec4::new(u, v, s, 0.0)
}

impl Renderer {
    pub fn new(ctx: &mut dyn RenderingBackend, atlas_pixels: &[u8], atlas_size: u16) -> Renderer {
        let atlas = ctx.new_texture_from_rgba8(atlas_size, atlas_size, atlas_pixels);
        ctx.texture_set_filter(atlas, FilterMode::Nearest, MipmapFilterMode::None);
        let f4 = |n: &str| UniformDesc::new(n, UniformType::Float4);
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
                ShaderMeta {
                    images: vec!["tex".to_string()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("mvp", UniformType::Mat4),
                            f4("cam"),
                            f4("fog"),
                            f4("params"),
                            f4("ambient"),
                            f4("water"),
                            f4("lava"),
                            f4("sky_top"),
                            f4("sun"),
                        ],
                    },
                },
            )
            .expect("shader compile failed");
        let attrs = [
            VertexAttribute::new("in_pos", VertexFormat::Float3),
            VertexAttribute::new("in_uv", VertexFormat::Float2),
            VertexAttribute::new("in_color", VertexFormat::Byte4),
        ];
        let base = PipelineParams {
            depth_test: Comparison::LessOrEqual,
            depth_write: true,
            cull_face: CullFace::Nothing,
            ..Default::default()
        };
        let opaque = ctx.new_pipeline(&[BufferLayout::default()], &attrs, shader, base);
        let translucent = ctx.new_pipeline(
            &[BufferLayout::default()],
            &attrs,
            shader,
            PipelineParams {
                // miniquad turns the depth *test* off when depth_write is false, which made water
                // show through leaves and glass; translucent sections are sorted back to front anyway
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..base
            },
        );

        let sky_shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: SKY_VERTEX, fragment: SKY_FRAGMENT },
                ShaderMeta {
                    images: vec![],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![UniformDesc::new("inv_vp", UniformType::Mat4), f4("sun"), f4("top"), f4("horizon"), f4("params")],
                    },
                },
            )
            .expect("sky shader compile failed");
        // depth_write off also disables the depth test, which is what the sky wants
        let sky = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[VertexAttribute::new("in_pos", VertexFormat::Float2)],
            sky_shader,
            PipelineParams { depth_write: false, cull_face: CullFace::Nothing, ..Default::default() },
        );
        let tri: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
        let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&tri));
        let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u16, 1, 2]));
        let sky_bindings = Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: vec![] };

        Renderer { opaque, translucent, sky, sky_bindings, atlas, sections: HashMap::new() }
    }

    pub fn set_section(&mut self, ctx: &mut dyn RenderingBackend, key: (i32, i32, i32), solid: &MeshData, trans: &MeshData) {
        let old = self.sections.remove(&key).unwrap_or_default();
        free(ctx, old.solid);
        free(ctx, old.trans);
        let s = GpuSection { solid: upload(ctx, solid), trans: upload(ctx, trans) };
        if s.solid.is_some() || s.trans.is_some() {
            self.sections.insert(key, s);
        }
    }

    pub fn remove_chunk(&mut self, ctx: &mut dyn RenderingBackend, cx: i32, cz: i32) {
        for sy in 0..SECTIONS {
            if let Some(s) = self.sections.remove(&(cx, sy, cz)) {
                free(ctx, s.solid);
                free(ctx, s.trans);
            }
        }
    }

    pub fn clear(&mut self, ctx: &mut dyn RenderingBackend) {
        for (_, s) in self.sections.drain() {
            free(ctx, s.solid);
            free(ctx, s.trans);
        }
    }

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    fn visible(vp: &Mat4, key: (i32, i32, i32)) -> bool {
        let min = Vec3::new((key.0 * CS) as f32, (key.1 * CS) as f32, (key.2 * CS) as f32);
        let size = CS as f32;
        let mut out = [true; 6];
        for i in 0..8 {
            let c = min + Vec3::new(
                if i & 1 != 0 { size } else { 0.0 },
                if i & 2 != 0 { size } else { 0.0 },
                if i & 4 != 0 { size } else { 0.0 },
            );
            let p = *vp * c.extend(1.0);
            let checks = [p.x < -p.w, p.x > p.w, p.y < -p.w, p.y > p.w, p.z < -p.w, p.z > p.w];
            for k in 0..6 {
                out[k] &= checks[k];
            }
        }
        !out.iter().any(|&o| o)
    }

    /// Draws the sky and all sections. Returns number of draw calls.
    pub fn draw(&self, ctx: &mut dyn RenderingBackend, fp: &FrameParams) -> usize {
        let sky = fp.fog_color;
        ctx.begin_default_pass(PassAction::Clear {
            color: Some((sky[0], sky[1], sky[2], 1.0)),
            depth: Some(1.0),
            stencil: None,
        });
        let v4 = |c: [f32; 3], w: f32| Vec4::new(c[0], c[1], c[2], w);

        // sky
        ctx.apply_pipeline(&self.sky);
        ctx.apply_bindings(&self.sky_bindings);
        let su = SkyUniforms {
            inv_vp: fp.view_proj.inverse(),
            sun: fp.sun_dir.extend(fp.daylight.clamp(0.0, 1.0)),
            top: v4(fp.sky_top, 1.0),
            horizon: v4(fp.fog_color, 1.0),
            params: Vec4::new(fp.time, 0.0, if fp.underworld { 1.0 } else { 0.0 }, 0.0),
        };
        ctx.apply_uniforms(UniformsSource::table(&su));
        ctx.draw(0, 3, 1);

        let uniforms = Uniforms {
            mvp: fp.view_proj,
            cam: fp.cam.extend(fp.time),
            fog: v4(fp.fog_color, 1.0),
            params: Vec4::new(fp.daylight, fp.fog_start, fp.fog_end, 1.0),
            ambient: v4(fp.ambient, 0.0),
            water: tile_vec(tile::WATER),
            lava: tile_vec(tile::LAVA),
            sky_top: v4(fp.sky_top, 1.0),
            sun: fp.sun_dir.extend(if fp.underworld { 0.0 } else { fp.daylight.clamp(0.0, 1.0) * 0.9 }),
        };
        let mut calls = 1;
        let mut visible: Vec<(&(i32, i32, i32), &GpuSection)> = self
            .sections
            .iter()
            .filter(|(k, _)| {
                let cx = (k.0 * CS + CS / 2) as f32 - fp.cam.x;
                let cz = (k.2 * CS + CS / 2) as f32 - fp.cam.z;
                (cx * cx + cz * cz).sqrt() < fp.fog_end + CS as f32 && Self::visible(&fp.view_proj, **k)
            })
            .collect();

        ctx.apply_pipeline(&self.opaque);
        ctx.apply_uniforms(UniformsSource::table(&uniforms));
        for (_, s) in &visible {
            if let Some(m) = &s.solid {
                ctx.apply_bindings(&Bindings { vertex_buffers: vec![m.vb], index_buffer: m.ib, images: vec![self.atlas] });
                ctx.draw(0, m.count, 1);
                calls += 1;
            }
        }

        // translucent: back to front
        let dist = |k: &(i32, i32, i32)| {
            let c = Vec3::new((k.0 * CS) as f32 + 8.0, (k.1 * CS) as f32 + 8.0, (k.2 * CS) as f32 + 8.0);
            (c - fp.cam).length_squared()
        };
        visible.retain(|(_, s)| s.trans.is_some());
        visible.sort_by(|a, b| dist(b.0).partial_cmp(&dist(a.0)).unwrap());
        ctx.apply_pipeline(&self.translucent);
        ctx.apply_uniforms(UniformsSource::table(&uniforms));
        for (_, s) in &visible {
            let m = s.trans.as_ref().unwrap();
            ctx.apply_bindings(&Bindings { vertex_buffers: vec![m.vb], index_buffer: m.ib, images: vec![self.atlas] });
            ctx.draw(0, m.count, 1);
            calls += 1;
        }
        ctx.end_render_pass();
        calls
    }
}
