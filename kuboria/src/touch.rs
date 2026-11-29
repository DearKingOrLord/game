//! On-screen touch controls for phones and tablets.

use crate::text;
use macroquad::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Button {
    Jump,
    Break,
    Place,
    Down,
    Fly,
    Blocks,
    Menu,
}

const BUTTONS: [Button; 7] = [
    Button::Jump,
    Button::Break,
    Button::Place,
    Button::Down,
    Button::Fly,
    Button::Blocks,
    Button::Menu,
];

#[derive(Default)]
pub struct TouchControls {
    /// Becomes true after the first touch; switches the game to touch mode.
    pub active: bool,
    move_touch: Option<(u64, Vec2, Vec2)>, // id, origin, current
    look_touch: Option<(u64, Vec2)>,       // id, last position
    button_touches: HashMap<u64, Button>,
    pressed: Vec<Button>,
    // results for this frame
    pub look_delta: Vec2,
    pub tapped_slot: Option<usize>,
}

/// UI scale factor based on the screen height.
pub fn ui_scale() -> f32 {
    (screen_height() / 400.0).clamp(0.75, 2.0)
}

/// Hotbar geometry shared by drawing and touch hit-testing: (x0, y0, slot size)
pub fn hotbar_layout() -> (f32, f32, f32) {
    let (w, h) = (screen_width(), screen_height());
    let slot = (w * 0.05).clamp(30.0, 50.0);
    (w / 2.0 - slot * 4.5, h - slot - 8.0, slot)
}

fn button_geom(b: Button) -> (Vec2, f32) {
    let (w, h) = (screen_width(), screen_height());
    let u = ui_scale();
    match b {
        Button::Jump => (vec2(w - 70.0 * u, h - 80.0 * u), 40.0 * u),
        Button::Break => (vec2(w - 70.0 * u, h - 185.0 * u), 34.0 * u),
        Button::Place => (vec2(w - 168.0 * u, h - 125.0 * u), 34.0 * u),
        Button::Down => (vec2(w - 160.0 * u, h - 40.0 * u), 24.0 * u),
        Button::Fly => (vec2(w - 160.0 * u, 32.0 * u), 22.0 * u),
        Button::Blocks => (vec2(w - 100.0 * u, 32.0 * u), 22.0 * u),
        Button::Menu => (vec2(w - 40.0 * u, 32.0 * u), 22.0 * u),
    }
}

fn label(b: Button) -> &'static str {
    match b {
        Button::Jump => "ПРЫЖОК",
        Button::Break => "ЛОМАТЬ",
        Button::Place => "СТАВИТЬ",
        Button::Down => "ВНИЗ",
        Button::Fly => "ПОЛЁТ",
        Button::Blocks => "БЛОКИ",
        Button::Menu => "||",
    }
}

impl TouchControls {
    /// Process this frame's touches. `playing` is false while a menu is open.
    pub fn update(&mut self, playing: bool) {
        self.pressed.clear();
        self.look_delta = Vec2::ZERO;
        self.tapped_slot = None;
        let list = touches();
        if !list.is_empty() {
            self.active = true;
        }
        if !playing {
            self.move_touch = None;
            self.look_touch = None;
            self.button_touches.clear();
            return;
        }
        let (hx, hy, slot) = hotbar_layout();
        for t in &list {
            let p = t.position;
            match t.phase {
                TouchPhase::Started => {
                    if p.y >= hy && p.y <= hy + slot && p.x >= hx && p.x < hx + slot * 9.0 {
                        self.tapped_slot = Some(((p.x - hx) / slot) as usize);
                    } else if let Some(b) = BUTTONS.iter().copied().find(|&b| {
                        let (c, r) = button_geom(b);
                        p.distance(c) <= r * 1.15
                    }) {
                        self.button_touches.insert(t.id, b);
                        self.pressed.push(b);
                    } else if p.x < screen_width() * 0.4 {
                        if self.move_touch.is_none() {
                            self.move_touch = Some((t.id, p, p));
                        }
                    } else if self.look_touch.is_none() {
                        self.look_touch = Some((t.id, p));
                    }
                }
                TouchPhase::Moved | TouchPhase::Stationary => {
                    if let Some((id, _, cur)) = &mut self.move_touch {
                        if *id == t.id {
                            *cur = p;
                        }
                    }
                    if let Some((id, last)) = &mut self.look_touch {
                        if *id == t.id {
                            self.look_delta += p - *last;
                            *last = p;
                        }
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    self.button_touches.remove(&t.id);
                    if self.move_touch.map(|m| m.0) == Some(t.id) {
                        self.move_touch = None;
                    }
                    if self.look_touch.map(|m| m.0) == Some(t.id) {
                        self.look_touch = None;
                    }
                }
            }
        }
        // forget touches that vanished without an "ended" event
        let alive: Vec<u64> = list.iter().map(|t| t.id).collect();
        self.button_touches.retain(|id, _| alive.contains(id));
        if self.move_touch.is_some_and(|m| !alive.contains(&m.0)) {
            self.move_touch = None;
        }
        if self.look_touch.is_some_and(|m| !alive.contains(&m.0)) {
            self.look_touch = None;
        }
    }

    pub fn held(&self, b: Button) -> bool {
        self.button_touches.values().any(|&x| x == b)
    }

    pub fn pressed(&self, b: Button) -> bool {
        self.pressed.contains(&b)
    }

    /// (strafe, forward, sprint)
    pub fn movement(&self) -> (f32, f32, bool) {
        match self.move_touch {
            Some((_, origin, cur)) => {
                let r = 55.0 * ui_scale();
                let d = (cur - origin) / r;
                let len = d.length();
                let sprint = len > 1.5;
                let d = if len > 1.0 { d / len } else { d };
                // small dead zone
                if len < 0.12 {
                    (0.0, 0.0, false)
                } else {
                    (d.x, -d.y, sprint)
                }
            }
            None => (0.0, 0.0, false),
        }
    }

    pub fn draw(&self, flying: bool) {
        let u = ui_scale();
        // joystick
        let r = 55.0 * u;
        let (origin, knob) = match self.move_touch {
            Some((_, o, c)) => {
                let d = c - o;
                let d = if d.length() > r { d.normalize() * r } else { d };
                (o, o + d)
            }
            None => {
                let o = vec2(110.0 * u, screen_height() - 110.0 * u);
                (o, o)
            }
        };
        let alpha = if self.move_touch.is_some() { 0.35 } else { 0.18 };
        draw_circle(origin.x, origin.y, r, Color::new(1.0, 1.0, 1.0, alpha * 0.6));
        draw_circle_lines(origin.x, origin.y, r, 2.0, Color::new(1.0, 1.0, 1.0, alpha + 0.2));
        draw_circle(knob.x, knob.y, r * 0.42, Color::new(1.0, 1.0, 1.0, alpha + 0.25));

        for b in BUTTONS {
            let (c, rad) = button_geom(b);
            let on = self.held(b) || (b == Button::Fly && flying);
            let fill = if on { Color::new(1.0, 1.0, 1.0, 0.5) } else { Color::new(0.0, 0.0, 0.0, 0.3) };
            draw_circle(c.x, c.y, rad, fill);
            draw_circle_lines(c.x, c.y, rad, 2.0, Color::new(1.0, 1.0, 1.0, 0.6));
            let text = label(b);
            // shrink long labels so they fit inside the circle
            let mut size = (rad * 0.42).max(11.0);
            let w = text::measure(text, size as u16).width;
            if w > rad * 1.7 {
                size *= rad * 1.7 / w;
            }
            let m = text::measure(text, size as u16);
            text::draw(text, c.x - m.width / 2.0, c.y + m.height / 2.0 - 1.0, size, WHITE);
        }
    }
}
