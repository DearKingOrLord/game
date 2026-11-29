//! Raw miniquad renderer for chunk meshes (static GPU buffers, fog, day light).

use crate::mesher::{MeshData, Vertex};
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

varying highp vec2 uv;
varying mediump vec3 col;
varying highp float fogf;

void main() {
    gl_Position = mvp * vec4(in_pos, 1.0);
    uv = in_uv;
    vec4 c = in_color / 255.0;
    float light = 0.07 + 0.93 * c.a * params.x;
    col = c.rgb * light;
    float d = length(in_pos.xz - cam.xz);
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

uniform sampler2D tex;
uniform highp vec4 fog;
uniform highp vec4 params;

void main() {
    vec4 t = texture2D(tex, uv);
    if (t.a < 0.1) discard;
    vec3 c = mix(t.rgb * col, fog.rgb, fogf);
    gl_FragColor = vec4(c, t.a * params.w);
}"#;

#[repr(C)]
struct Uniforms {
    mvp: Mat4,
    cam: Vec4,
    fog: Vec4,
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
    atlas: TextureId,
    sections: HashMap<(i32, i32, i32), GpuSection>,
}

pub struct FrameParams {
    pub view_proj: Mat4,
    pub cam: Vec3,
    pub fog_color: [f32; 3],
    pub daylight: f32,
    pub fog_start: f32,
    pub fog_end: f32,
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

impl Renderer {
    pub fn new(ctx: &mut dyn RenderingBackend, atlas_pixels: &[u8], atlas_size: u16) -> Renderer {
        let atlas = ctx.new_texture_from_rgba8(atlas_size, atlas_size, atlas_pixels);
        ctx.texture_set_filter(atlas, FilterMode::Nearest, MipmapFilterMode::None);
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
                ShaderMeta {
                    images: vec!["tex".to_string()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("mvp", UniformType::Mat4),
                            UniformDesc::new("cam", UniformType::Float4),
                            UniformDesc::new("fog", UniformType::Float4),
                            UniformDesc::new("params", UniformType::Float4),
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
        Renderer { opaque, translucent, atlas, sections: HashMap::new() }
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

    /// Draws all sections. Returns number of draw calls.
    pub fn draw(&self, ctx: &mut dyn RenderingBackend, fp: &FrameParams, sky: [f32; 3]) -> usize {
        ctx.begin_default_pass(PassAction::Clear {
            color: Some((sky[0], sky[1], sky[2], 1.0)),
            depth: Some(1.0),
            stencil: None,
        });
        let mut uniforms = Uniforms {
            mvp: fp.view_proj,
            cam: fp.cam.extend(0.0),
            fog: Vec4::new(fp.fog_color[0], fp.fog_color[1], fp.fog_color[2], 1.0),
            params: Vec4::new(fp.daylight, fp.fog_start, fp.fog_end, 1.0),
        };
        let mut calls = 0;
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
                ctx.apply_bindings(&Bindings {
                    vertex_buffers: vec![m.vb],
                    index_buffer: m.ib,
                    images: vec![self.atlas],
                });
                ctx.draw(0, m.count, 1);
                calls += 1;
            }
        }

        // translucent: back to front
        let dist = |k: &(i32, i32, i32)| {
            let c = Vec3::new(
                (k.0 * CS) as f32 + 8.0,
                (k.1 * CS) as f32 + 8.0,
                (k.2 * CS) as f32 + 8.0,
            );
            (c - fp.cam).length_squared()
        };
        visible.retain(|(_, s)| s.trans.is_some());
        visible.sort_by(|a, b| dist(b.0).partial_cmp(&dist(a.0)).unwrap());
        ctx.apply_pipeline(&self.translucent);
        uniforms.params.w = 1.0;
        ctx.apply_uniforms(UniformsSource::table(&uniforms));
        for (_, s) in &visible {
            let m = s.trans.as_ref().unwrap();
            ctx.apply_bindings(&Bindings {
                vertex_buffers: vec![m.vb],
                index_buffer: m.ib,
                images: vec![self.atlas],
            });
            ctx.draw(0, m.count, 1);
            calls += 1;
        }
        ctx.end_render_pass();
        calls
    }
}

#[allow(dead_code)]
fn _assert_vertex_size() {
    let _: [u8; 24] = [0; std::mem::size_of::<Vertex>()];
}
