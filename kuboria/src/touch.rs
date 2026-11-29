//! Phone controls in the style of mobile block games: arrow buttons, jump button,
//! drag to look, tap to use/attack, hold to break.

use crate::text;
use crate::ui;
use macroquad::prelude::*;

/// UI scale factor based on the screen height.
pub fn ui_scale() -> f32 {
    (ui::sh() / 400.0).clamp(0.75, 2.0)
}

/// Hotbar geometry shared by drawing and hit-testing: (x0, y0, slot size)
pub fn hotbar_layout() -> (f32, f32, f32) {
    let (w, h) = (ui::sw(), ui::sh());
    let slot = (w * 0.05).clamp(30.0, 46.0);
    (w / 2.0 - slot * 4.5, h - slot - 4.0, slot)
}

/// The "more" button right of the hotbar that opens the inventory.
pub fn more_button_rect() -> Rect {
    let (x0, y0, slot) = hotbar_layout();
    Rect::new(x0 + slot * 9.0 + 4.0, y0, slot, slot)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pad {
    Up,
    Down,
    Left,
    Right,
    Center,
}

fn pad_size() -> f32 {
    44.0 * ui_scale()
}

fn pad_origin() -> Vec2 {
    let s = pad_size();
    vec2(12.0 * ui_scale(), ui::sh() - s * 3.0 - 10.0 * ui_scale())
}

fn pad_rect(p: Pad) -> Rect {
    let s = pad_size();
    let o = pad_origin();
    let (cx, cy) = match p {
        Pad::Up => (1.0, 0.0),
        Pad::Left => (0.0, 1.0),
        Pad::Center => (1.0, 1.0),
        Pad::Right => (2.0, 1.0),
        Pad::Down => (1.0, 2.0),
    };
    Rect::new(o.x + cx * s, o.y + cy * s, s - 4.0, s - 4.0)
}

fn pad_at(p: Vec2) -> Option<Pad> {
    [Pad::Up, Pad::Down, Pad::Left, Pad::Right, Pad::Center]
        .into_iter()
        .find(|&b| pad_rect(b).contains(p))
}

fn in_pad_area(p: Vec2) -> bool {
    let s = pad_size();
    let o = pad_origin();
    Rect::new(o.x - 10.0, o.y - 10.0, s * 3.0 + 20.0, s * 3.0 + 20.0).contains(p)
}

pub fn jump_rect() -> Rect {
    let s = pad_size() * 1.25;
    Rect::new(ui::sw() - s - 18.0 * ui_scale(), ui::sh() - s - 30.0 * ui_scale(), s, s)
}

pub fn pause_rect() -> Rect {
    let s = 34.0 * ui_scale();
    Rect::new(ui::sw() - s - 8.0, 8.0, s, s)
}

#[derive(Clone, Copy)]
enum Role {
    Pad,
    Jump,
    Look {
        start: Vec2,
        last: Vec2,
        t0: f64,
        dragged: bool,
        holding: bool,
    },
    Ignore,
}

#[derive(Default)]
pub struct TouchControls {
    /// Becomes true after the first touch; switches the game to touch mode.
    pub active: bool,
    roles: Vec<(u64, Role)>,
    pub sneak_toggle: bool,
    last_jump_tap: f64,
    last_up_tap: f64,
    /// running: double tap on the forward arrow and keep holding it
    pub sprint: bool,
    // results for this frame
    pub look_delta: Vec2,
    pub tap: Option<Vec2>,
    pub hold: Option<Vec2>,
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub descend: bool,
    pub double_jump: bool,
    pub pause: bool,
    pub inventory: bool,
    pub tapped_slot: Option<usize>,
}

impl TouchControls {
    /// A finger touched the screen: decide what it controls.
    fn begin(&mut self, id: u64, p: Vec2, now: f64, flying: bool) {
        let (hx, hy, slot) = hotbar_layout();
        let role = if p.y >= hy && p.y <= hy + slot && p.x >= hx && p.x < hx + slot * 9.0 {
            self.tapped_slot = Some(((p.x - hx) / slot) as usize);
            Role::Ignore
        } else if more_button_rect().contains(p) {
            self.inventory = true;
            Role::Ignore
        } else if pause_rect().contains(p) {
            self.pause = true;
            Role::Ignore
        } else if jump_rect().contains(p) {
            if now - self.last_jump_tap < 0.35 {
                self.double_jump = true;
            }
            self.last_jump_tap = now;
            Role::Jump
        } else if in_pad_area(p) {
            match pad_at(p) {
                Some(Pad::Center) if !flying => self.sneak_toggle = !self.sneak_toggle,
                Some(Pad::Up) => {
                    if now - self.last_up_tap < 0.4 {
                        self.sprint = true;
                    }
                    self.last_up_tap = now;
                }
                _ => {}
            }
            Role::Pad
        } else {
            Role::Look {
                start: p,
                last: p,
                t0: now,
                dragged: false,
                holding: false,
            }
        };
        self.roles.retain(|(i, _)| *i != id);
        self.roles.push((id, role));
    }

    pub fn update(&mut self, playing: bool, flying: bool) {
        self.look_delta = Vec2::ZERO;
        self.tap = None;
        self.hold = None;
        self.forward = 0.0;
        self.strafe = 0.0;
        self.jump = false;
        self.descend = false;
        self.double_jump = false;
        self.pause = false;
        self.inventory = false;
        self.tapped_slot = None;
        let list = touches();
        if !list.is_empty() {
            self.active = true;
        }
        if !playing {
            self.roles.clear();
            return;
        }
        let now = get_time();
        for t in &list {
            let p = t.position / ui::dpi();
            match t.phase {
                TouchPhase::Started => self.begin(t.id, p, now, flying),
                TouchPhase::Moved | TouchPhase::Stationary => {
                    if let Some((_, role)) = self.roles.iter_mut().find(|(id, _)| *id == t.id) {
                        if let Role::Look {
                            start,
                            last,
                            t0,
                            dragged,
                            holding,
                        } = role
                        {
                            if !*holding && !*dragged && p.distance(*start) > 12.0 {
                                *dragged = true;
                            }
                            if !*dragged && !*holding && now - *t0 > 0.3 {
                                *holding = true;
                            }
                            if *dragged {
                                self.look_delta += p - *last;
                            }
                            *last = p;
                        }
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    // a quick tap can begin and end within one frame: we then only see the end
                    if t.phase == TouchPhase::Ended && !self.roles.iter().any(|(id, _)| *id == t.id) {
                        self.begin(t.id, p, now, flying);
                    }
                    if let Some(i) = self.roles.iter().position(|(id, _)| *id == t.id) {
                        if let Role::Look {
                            start,
                            t0,
                            dragged,
                            holding,
                            ..
                        } = self.roles[i].1
                        {
                            if !dragged && !holding && now - t0 < 0.3 && t.phase == TouchPhase::Ended {
                                self.tap = Some(start);
                            }
                        }
                        self.roles.remove(i);
                    }
                }
            }
        }
        // per-frame state from active touches
        let alive: Vec<u64> = list.iter().map(|t| t.id).collect();
        self.roles.retain(|(id, _)| alive.contains(id));
        for t in &list {
            let Some((_, role)) = self.roles.iter().find(|(id, _)| *id == t.id) else {
                continue;
            };
            match role {
                Role::Pad => match pad_at(t.position / ui::dpi()) {
                    Some(Pad::Up) => self.forward = 1.0,
                    Some(Pad::Down) => self.forward = -1.0,
                    Some(Pad::Left) => self.strafe = -1.0,
                    Some(Pad::Right) => self.strafe = 1.0,
                    Some(Pad::Center) if flying => self.descend = true,
                    _ => {}
                },
                Role::Jump => self.jump = true,
                Role::Look {
                    holding: true, last, ..
                } => self.hold = Some(*last),
                _ => {}
            }
        }
        // running stops as soon as the forward arrow is let go
        if self.forward <= 0.0 {
            self.sprint = false;
        }
    }

    pub fn draw(&self, flying: bool, break_progress: Option<(Vec2, f32)>) {
        let u = ui_scale();
        let held_pad: Vec<Pad> = touches()
            .iter()
            .filter_map(|t| pad_at(t.position / ui::dpi()))
            .collect();
        for p in [Pad::Up, Pad::Down, Pad::Left, Pad::Right, Pad::Center] {
            let r = pad_rect(p);
            let on = held_pad.contains(&p) || (p == Pad::Center && self.sneak_toggle && !flying);
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                Color::new(0.1, 0.1, 0.1, if on { 0.55 } else { 0.3 }),
            );
            draw_rectangle_lines(
                r.x,
                r.y,
                r.w,
                r.h,
                2.0,
                Color::new(1.0, 1.0, 1.0, if on { 0.9 } else { 0.5 }),
            );
            let c = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
            let a = r.w * 0.22;
            let col = if p == Pad::Up && self.sprint {
                Color::new(1.0, 0.85, 0.3, 1.0)
            } else {
                Color::new(1.0, 1.0, 1.0, 0.85)
            };
            match p {
                Pad::Up => draw_triangle(c + vec2(0.0, -a), c + vec2(-a, a * 0.7), c + vec2(a, a * 0.7), col),
                Pad::Down => draw_triangle(c + vec2(0.0, a), c + vec2(-a, -a * 0.7), c + vec2(a, -a * 0.7), col),
                Pad::Left => draw_triangle(c + vec2(-a, 0.0), c + vec2(a * 0.7, -a), c + vec2(a * 0.7, a), col),
                Pad::Right => draw_triangle(c + vec2(a, 0.0), c + vec2(-a * 0.7, -a), c + vec2(-a * 0.7, a), col),
                Pad::Center => {
                    if flying {
                        draw_triangle(c + vec2(0.0, a), c + vec2(-a, -a * 0.5), c + vec2(a, -a * 0.5), col);
                    } else {
                        draw_circle_lines(c.x, c.y, a, 2.0, col);
                        if self.sneak_toggle {
                            draw_circle(c.x, c.y, a * 0.6, col);
                        }
                    }
                }
            }
        }
        // jump
        let r = jump_rect();
        let on = self.jump;
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            Color::new(0.1, 0.1, 0.1, if on { 0.55 } else { 0.3 }),
        );
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(1.0, 1.0, 1.0, 0.6));
        let c = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let a = r.w * 0.2;
        draw_triangle(
            c + vec2(0.0, -a * 1.2),
            c + vec2(-a, a * 0.3),
            c + vec2(a, a * 0.3),
            WHITE,
        );
        draw_rectangle(c.x - a * 0.35, c.y + a * 0.3, a * 0.7, a * 0.7, WHITE);
        if flying {
            let m = text::measure("полёт", (12.0 * u) as u16);
            text::draw("полёт", c.x - m.width / 2.0, r.y - 6.0, 12.0 * u, WHITE);
        }
        // pause
        let r = pause_rect();
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.1, 0.1, 0.35));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(1.0, 1.0, 1.0, 0.6));
        draw_rectangle(r.x + r.w * 0.3, r.y + r.h * 0.25, r.w * 0.13, r.h * 0.5, WHITE);
        draw_rectangle(r.x + r.w * 0.57, r.y + r.h * 0.25, r.w * 0.13, r.h * 0.5, WHITE);
        // breaking progress ring at the finger
        if let Some((p, f)) = break_progress {
            let rad = 26.0 * u;
            draw_circle_lines(p.x, p.y, rad, 3.0, Color::new(1.0, 1.0, 1.0, 0.4));
            let segs = 24;
            let n = (segs as f32 * f.clamp(0.0, 1.0)) as i32;
            for i in 0..n {
                let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 / segs as f32 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / segs as f32;
                draw_line(
                    p.x + a0.cos() * rad,
                    p.y + a0.sin() * rad,
                    p.x + a1.cos() * rad,
                    p.y + a1.sin() * rad,
                    4.0,
                    WHITE,
                );
            }
        }
    }
}
