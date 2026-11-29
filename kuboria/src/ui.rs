//! Interface building blocks: stone panels, slots, buttons and item icons.

use crate::atlas::ATLAS;
use crate::blocks::Shape;
use crate::items::{Item, Stack};
use crate::mesher::tile_uv;
use crate::text;
use macroquad::prelude::*;

/// Device pixels per interface pixel (above 1 on sharp screens with high-res rendering).
pub fn dpi() -> f32 {
    screen_dpi_scale().max(1.0)
}

/// Screen size in interface pixels (macroquad already reports logical pixels;
/// only raw touch positions are in device pixels).
pub fn sw() -> f32 {
    screen_width()
}

pub fn sh() -> f32 {
    screen_height()
}

pub fn mouse() -> (f32, f32) {
    mouse_position()
}

/// Switches drawing to interface coordinates (top-left origin, interface pixels).
pub fn begin_ui() {
    // like Camera2D::from_display_rect, but with y pointing down
    let (w, h) = (sw(), sh());
    set_camera(&Camera2D { target: vec2(w / 2.0, h / 2.0), zoom: vec2(2.0 / w, 2.0 / h), ..Default::default() });
}

pub const PANEL: Color = Color::new(0.76, 0.74, 0.70, 0.97);
pub const PANEL_TEXT: Color = Color::new(0.22, 0.2, 0.18, 1.0);

fn bevel(r: Rect, light: Color, dark: Color, t: f32) {
    draw_rectangle(r.x, r.y, r.w, t, light);
    draw_rectangle(r.x, r.y, t, r.h, light);
    draw_rectangle(r.x, r.y + r.h - t, r.w, t, dark);
    draw_rectangle(r.x + r.w - t, r.y, t, r.h, dark);
}

pub fn panel(r: Rect) {
    draw_rectangle(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, Color::new(0.1, 0.09, 0.08, 1.0));
    draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
    bevel(r, Color::new(1.0, 1.0, 0.98, 0.9), Color::new(0.45, 0.43, 0.4, 1.0), 3.0);
}

pub fn slot_bg(r: Rect, highlight: bool) {
    draw_rectangle(r.x, r.y, r.w, r.h, if highlight { Color::new(0.62, 0.6, 0.57, 1.0) } else { Color::new(0.48, 0.47, 0.45, 1.0) });
    bevel(r, Color::new(0.3, 0.29, 0.28, 1.0), Color::new(0.95, 0.94, 0.92, 1.0), 2.0);
}

pub fn mouse_in(r: Rect) -> bool {
    let (mx, my) = mouse();
    r.contains(vec2(mx, my))
}

/// Stone-style button. Returns true when clicked.
pub fn button(r: Rect, label: &str, enabled: bool) -> bool {
    let hover = enabled && mouse_in(r);
    let base = if !enabled {
        Color::new(0.32, 0.32, 0.32, 0.95)
    } else if hover {
        Color::new(0.5, 0.55, 0.68, 0.98)
    } else {
        Color::new(0.45, 0.45, 0.45, 0.98)
    };
    draw_rectangle(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, Color::new(0.05, 0.05, 0.05, 1.0));
    draw_rectangle(r.x, r.y, r.w, r.h, base);
    bevel(r, Color::new(1.0, 1.0, 1.0, 0.35), Color::new(0.0, 0.0, 0.0, 0.35), 2.0);
    let size = (r.h * 0.48).min(26.0);
    let mut s = size;
    let w = text::measure(label, s as u16).width;
    if w > r.w - 12.0 {
        s *= (r.w - 12.0) / w;
    }
    let m = text::measure(label, s as u16);
    let col = if enabled { WHITE } else { Color::new(0.65, 0.65, 0.65, 1.0) };
    text::draw(label, r.x + r.w / 2.0 - m.width / 2.0 + 1.5, r.y + r.h / 2.0 + m.height / 2.0 + 1.5, s, Color::new(0.1, 0.1, 0.1, 0.8));
    text::draw(label, r.x + r.w / 2.0 - m.width / 2.0, r.y + r.h / 2.0 + m.height / 2.0, s, col);
    enabled && hover && is_mouse_button_pressed(MouseButton::Left)
}

/// Horizontal slider for whole numbers; drag or tap anywhere on it. Returns the new value.
pub fn slider(r: Rect, label: &str, value: i32, min: i32, max: i32) -> i32 {
    draw_rectangle(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, Color::new(0.05, 0.05, 0.05, 1.0));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.22, 0.22, 0.24, 0.98));
    let f = (value - min) as f32 / (max - min).max(1) as f32;
    let knob_w = (r.h * 0.45).max(10.0);
    let kx = r.x + f * (r.w - knob_w);
    draw_rectangle(r.x, r.y, kx - r.x + knob_w / 2.0, r.h, Color::new(0.3, 0.42, 0.62, 0.9));
    draw_rectangle(kx, r.y - 1.0, knob_w, r.h + 2.0, Color::new(0.78, 0.78, 0.78, 1.0));
    bevel(Rect::new(kx, r.y - 1.0, knob_w, r.h + 2.0), Color::new(1.0, 1.0, 1.0, 0.6), Color::new(0.0, 0.0, 0.0, 0.45), 2.0);
    let size = (r.h * 0.46).min(24.0);
    let m = text::measure(label, size as u16);
    shadow_text(label, r.x + r.w / 2.0 - m.width / 2.0, r.y + r.h / 2.0 + m.height / 2.0, size, WHITE);
    let (mx, my) = mouse();
    let grab = Rect::new(r.x - 10.0, r.y - 6.0, r.w + 20.0, r.h + 12.0);
    if is_mouse_button_down(MouseButton::Left) && grab.contains(vec2(mx, my)) {
        let t = ((mx - r.x - knob_w / 2.0) / (r.w - knob_w)).clamp(0.0, 1.0);
        return min + (t * (max - min) as f32).round() as i32;
    }
    value
}

pub fn shadow_text(t: &str, x: f32, y: f32, size: f32, col: Color) {
    text::draw(t, x + size * 0.08, y + size * 0.08, size, Color::new(0.0, 0.0, 0.0, 0.7 * col.a));
    text::draw(t, x, y, size, col);
}

pub fn centered_text(t: &str, cx: f32, y: f32, size: f32, col: Color) {
    let w = text::measure(t, size as u16).width;
    shadow_text(t, cx - w / 2.0, y, size, col);
}

fn tex_quad(atlas: &Texture2D, pts: [Vec2; 4], tile_id: u16, shade: f32) {
    let (u0, v0, s) = tile_uv(tile_id);
    let c = Color::new(shade, shade, shade, 1.0);
    let uv = [vec2(u0, v0), vec2(u0 + s, v0), vec2(u0 + s, v0 + s), vec2(u0, v0 + s)];
    let vertices = (0..4)
        .map(|i| macroquad::models::Vertex::new2(pts[i].extend(0.0), uv[i], c))
        .collect();
    draw_mesh(&Mesh { vertices, indices: vec![0, 1, 2, 0, 2, 3], texture: Some(atlas.clone()) });
}

/// Draws an item icon inside a square at (x, y) of the given size.
pub fn draw_item(atlas: &Texture2D, item: Item, x: f32, y: f32, size: f32) {
    if let Some(b) = item.as_block().filter(|b| b.shape() == Shape::Cube) {
        // small isometric cube
        let t = b.tiles();
        let s = size * 0.92;
        let cx = x + size / 2.0;
        let top = y + size * 0.04;
        let hw = s * 0.45;
        let q = s * 0.25;
        let tt = vec2(cx, top);
        let r = vec2(cx + hw, top + q);
        let c = vec2(cx, top + q * 2.0);
        let l = vec2(cx - hw, top + q);
        let down = vec2(0.0, s * 0.5);
        tex_quad(atlas, [l, tt, r, c], t[2], 1.0);
        tex_quad(atlas, [l, c, c + down, l + down], t[4], 0.78);
        tex_quad(atlas, [c, r, r + down, c + down], t[0], 0.6);
    } else {
        let (u, v, s) = tile_uv(item.icon_tile());
        let px = ATLAS as f32;
        draw_texture_ex(
            atlas,
            x,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                source: Some(Rect::new(u * px, v * px, s * px, s * px)),
                ..Default::default()
            },
        );
    }
}

/// A single atlas tile drawn with a color tint.
pub fn draw_icon_tinted(atlas: &Texture2D, tile_id: u16, r: Rect, color: Color) {
    let (u, v, s) = tile_uv(tile_id);
    let px = ATLAS as f32;
    draw_texture_ex(
        atlas,
        r.x,
        r.y,
        color,
        DrawTextureParams {
            dest_size: Some(vec2(r.w, r.h)),
            source: Some(Rect::new(u * px, v * px, s * px, s * px)),
            ..Default::default()
        },
    );
}

/// Item icon plus count and durability bar.
pub fn draw_stack(atlas: &Texture2D, st: &Stack, r: Rect) {
    let pad = r.w * 0.12;
    draw_item(atlas, st.item, r.x + pad, r.y + pad, r.w - pad * 2.0);
    if st.count > 1 {
        let t = st.count.to_string();
        let size = (r.w * 0.38).max(11.0);
        let w = text::measure(&t, size as u16).width;
        shadow_text(&t, r.x + r.w - w - 2.0, r.y + r.h - 3.0, size, WHITE);
    }
    let max = st.item.max_durability();
    if max > 0 && st.damage > 0 {
        let f = 1.0 - st.damage as f32 / max as f32;
        let bw = r.w - pad * 2.0;
        draw_rectangle(r.x + pad, r.y + r.h - 5.0, bw, 3.0, BLACK);
        let col = Color::new((1.0 - f) * 1.2, f * 1.2, 0.1, 1.0);
        draw_rectangle(r.x + pad, r.y + r.h - 5.0, bw * f, 2.0, col);
    }
}

pub fn tooltip(t: &str, x: f32, y: f32) {
    let m = text::measure(t, 18);
    let r = Rect::new(x + 12.0, y - 26.0, m.width + 12.0, 26.0);
    let r = Rect::new(r.x.min(sw() - r.w - 4.0), r.y.max(4.0), r.w, r.h);
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.12, 0.05, 0.2, 0.94));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.35, 0.15, 0.6, 1.0));
    text::draw(t, r.x + 6.0, r.y + 19.0, 18.0, WHITE);
}
