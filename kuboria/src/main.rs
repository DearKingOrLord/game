//! Kuboria — an original voxel sandbox game written in Rust.

mod atlas;
mod blocks;
mod mesher;
mod noise;
mod player;
mod render;
mod storage;
mod text;
mod touch;
mod world;

use blocks::{tile, Block, Shape};
use macroquad::prelude::*;
use player::{raycast, Input, Player};
use render::{FrameParams, Renderer};
use macroquad::miniquad::date;
use touch::{Button, TouchControls};
use world::{chunk_of, World, CH, CS, SEA, SECTIONS};

const DAY_LENGTH: f32 = 600.0; // seconds for a full day/night cycle
const REACH: f32 = 6.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "Kuboria".to_owned(),
        window_width: 1280,
        window_height: 720,
        sample_count: if cfg!(target_arch = "wasm32") { 1 } else { 4 },
        ..Default::default()
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Screen {
    Playing,
    Paused,
    Inventory,
}

struct Game {
    world: World,
    player: Player,
    renderer: Renderer,
    atlas_tex: Texture2D,
    hotbar: [Block; 9],
    selected: usize,
    screen: Screen,
    time_of_day: f32,
    render_dist: i32,
    show_debug: bool,
    show_help: f32,
    mining: Option<((i32, i32, i32), f32)>,
    place_cooldown: f32,
    last_mouse: Vec2,
    message: Option<(String, f32)>,
    spawn: Vec3,
    draw_calls: usize,
    touch: TouchControls,
    autosave_timer: f32,
}

fn find_spawn(world: &World) -> Vec3 {
    // spiral outwards until we find dry land
    for r in 0..200 {
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let x = (a.cos() * r as f32 * 8.0) as i32;
            let z = (a.sin() * r as f32 * 8.0) as i32;
            let h = world.generator.height(x, z);
            if h > SEA + 1 && h < SEA + 25 {
                return vec3(x as f32 + 0.5, h as f32 + 1.0, z as f32 + 0.5);
            }
        }
    }
    vec3(0.5, (CH - 10) as f32, 0.5)
}

fn ctx() -> &'static mut dyn macroquad::miniquad::RenderingBackend {
    unsafe { get_internal_gl() }.quad_context
}

impl Game {
    fn new(new_world: bool) -> Game {
        let atlas = atlas::Atlas::generate();
        let size = atlas::ATLAS as u16;
        let renderer = Renderer::new(ctx(), &atlas.pixels, size);
        let atlas_tex = Texture2D::from_rgba8(size, size, &atlas.pixels);
        atlas_tex.set_filter(FilterMode::Nearest);

        let loaded = if new_world { None } else { storage::load().and_then(|d| World::from_bytes(&d).ok()) };
        let (world, player, time_of_day, msg) = match loaded {
            Some((w, p, t)) => {
                let mut pl = Player::new(vec3(p[0], p[1], p[2]));
                pl.yaw = p[3];
                pl.pitch = p[4];
                (w, pl, t, "Мир загружен".to_string())
            }
            None => {
                let seed = noise::hash64((date::now() * 1000.0) as u64);
                let w = World::new(seed);
                let spawn = find_spawn(&w);
                (w, Player::new(spawn), 0.08, format!("Новый мир, сид {}", seed))
            }
        };
        let spawn = find_spawn(&world);
        let mut g = Game {
            world,
            player,
            renderer,
            atlas_tex,
            hotbar: [
                Block::Grass,
                Block::Dirt,
                Block::Cobble,
                Block::Planks,
                Block::Log,
                Block::Glass,
                Block::Brick,
                Block::StoneBrick,
                Block::Sand,
            ],
            selected: 0,
            screen: Screen::Playing,
            time_of_day,
            render_dist: if cfg!(target_arch = "wasm32") { 6 } else { 8 },
            show_debug: false,
            show_help: 12.0,
            mining: None,
            place_cooldown: 0.0,
            last_mouse: Vec2::from(mouse_position()),
            message: Some((msg, 4.0)),
            spawn,
            draw_calls: 0,
            touch: TouchControls::default(),
            autosave_timer: 0.0,
        };
        // generate the area around the player before the first frame
        let (pcx, pcz) = chunk_of(g.player.pos.x.floor() as i32, g.player.pos.z.floor() as i32);
        for dz in -2..=2 {
            for dx in -2..=2 {
                if !g.world.is_loaded(pcx + dx, pcz + dz) {
                    g.world.load_chunk(pcx + dx, pcz + dz);
                }
            }
        }
        g
    }

    fn save(&mut self) {
        let p = &self.player;
        let data = self.world.to_bytes([p.pos.x, p.pos.y, p.pos.z, p.yaw, p.pitch], self.time_of_day);
        self.autosave_timer = 0.0;
        self.message = Some((
            match storage::save(&data) {
                Ok(()) => format!("Сохранено: {}", storage::location()),
                Err(e) => format!("Не удалось сохранить: {}", e),
            },
            3.0,
        ));
    }

    /// Autosave without a message on screen.
    fn save_quiet(&mut self) {
        let p = &self.player;
        let data = self.world.to_bytes([p.pos.x, p.pos.y, p.pos.z, p.yaw, p.pitch], self.time_of_day);
        self.autosave_timer = 0.0;
        let _ = storage::save(&data);
    }

    fn set_grab(&mut self, grab: bool) {
        // on touch screens there is no cursor to capture
        let grab = grab && !self.touch.active;
        set_cursor_grab(grab);
        show_mouse(!grab);
        self.last_mouse = Vec2::from(mouse_position());
    }

    /// Generate, mesh and unload chunks within a time budget.
    fn stream_chunks(&mut self) {
        let start = date::now();
        let budget = 0.010; // seconds per frame
        let (pcx, pcz) = chunk_of(self.player.pos.x.floor() as i32, self.player.pos.z.floor() as i32);
        let r = self.render_dist;

        let mut missing = Vec::new();
        for dz in -(r + 1)..=(r + 1) {
            for dx in -(r + 1)..=(r + 1) {
                if dx * dx + dz * dz <= (r + 1) * (r + 1) && !self.world.is_loaded(pcx + dx, pcz + dz) {
                    missing.push((dx * dx + dz * dz, pcx + dx, pcz + dz));
                }
            }
        }
        missing.sort();
        for (_, cx, cz) in missing {
            if (date::now() - start) as f32 > budget * 0.5 {
                break;
            }
            self.world.load_chunk(cx, cz);
        }

        let mut to_mesh: Vec<(i32, i32, i32)> = self
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.dirty.iter().any(|&d| d))
            .map(|(&(cx, cz), _)| ((cx - pcx).pow(2) + (cz - pcz).pow(2), cx, cz))
            .filter(|&(d, _, _)| d <= r * r)
            .collect();
        to_mesh.sort();
        for (_, cx, cz) in to_mesh {
            if (date::now() - start) as f32 > budget {
                break;
            }
            let ready = (-1..=1).all(|dz| (-1..=1).all(|dx| self.world.is_loaded(cx + dx, cz + dz)));
            if !ready {
                continue;
            }
            let dirty = self.world.chunks[&(cx, cz)].dirty;
            for sy in 0..SECTIONS {
                if dirty[sy as usize] {
                    let (s, t) = mesher::mesh_section(&self.world, cx, cz, sy);
                    self.renderer.set_section(ctx(), (cx, sy, cz), &s, &t);
                }
            }
            self.world.chunks.get_mut(&(cx, cz)).unwrap().dirty = [false; SECTIONS as usize];
        }

        // unload far chunks (player edits are kept in world.edits)
        let far: Vec<(i32, i32)> = self
            .world
            .chunks
            .keys()
            .filter(|&&(cx, cz)| (cx - pcx).abs() > r + 3 || (cz - pcz).abs() > r + 3)
            .copied()
            .collect();
        for (cx, cz) in far {
            self.world.chunks.remove(&(cx, cz));
            self.renderer.remove_chunk(ctx(), cx, cz);
        }
    }

    fn handle_input(&mut self, dt: f32) {
        self.touch.update(self.screen == Screen::Playing);
        if self.touch.pressed(Button::Menu) {
            self.screen = Screen::Paused;
            self.save_quiet();
        }
        if self.touch.pressed(Button::Blocks) {
            self.screen = Screen::Inventory;
        }
        if self.touch.pressed(Button::Fly) {
            self.player.flying = !self.player.flying;
            self.player.vel.y = 0.0;
        }
        if let Some(slot) = self.touch.tapped_slot {
            self.selected = slot;
        }
        if is_key_pressed(KeyCode::Escape) {
            match self.screen {
                Screen::Playing => {
                    self.screen = Screen::Paused;
                    self.set_grab(false);
                    self.save_quiet();
                }
                _ => {
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
            }
        }
        if is_key_pressed(KeyCode::E) {
            match self.screen {
                Screen::Playing => {
                    self.screen = Screen::Inventory;
                    self.set_grab(false);
                }
                Screen::Inventory => {
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
                _ => {}
            }
        }
        if is_key_pressed(KeyCode::F3) {
            self.show_debug = !self.show_debug;
        }
        if is_key_pressed(KeyCode::F1) {
            self.show_help = if self.show_help > 0.0 { 0.0 } else { 1e9 };
        }
        if is_key_pressed(KeyCode::F5) {
            self.save();
        }
        if is_key_pressed(KeyCode::Equal) || is_key_pressed(KeyCode::KpAdd) {
            self.render_dist = (self.render_dist + 1).min(16);
        }
        if is_key_pressed(KeyCode::Minus) || is_key_pressed(KeyCode::KpSubtract) {
            self.render_dist = (self.render_dist - 1).max(3);
        }

        // hotbar selection
        let keys = [
            KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5,
            KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9,
        ];
        for (i, k) in keys.iter().enumerate() {
            if is_key_pressed(*k) {
                self.selected = i;
            }
        }
        let wheel = mouse_wheel().1;
        if self.screen == Screen::Playing && wheel != 0.0 {
            let d = if wheel > 0.0 { 8 } else { 1 };
            self.selected = (self.selected + d) % 9;
        }

        let mouse = Vec2::from(mouse_position());
        let md = mouse - self.last_mouse;
        self.last_mouse = mouse;

        let mut input = Input { forward: 0.0, strafe: 0.0, jump: false, sneak: false, sprint: false };
        if self.screen == Screen::Playing {
            let (look, sens) = if self.touch.active {
                (self.touch.look_delta, 0.0065)
            } else {
                (md, 0.0026)
            };
            self.player.yaw += look.x * sens;
            self.player.pitch = (self.player.pitch - look.y * sens).clamp(-1.55, 1.55);

            let (ts, tf, tsprint) = self.touch.movement();
            input.strafe += ts;
            input.forward += tf;
            input.sprint = tsprint;

            if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
                input.forward += 1.0;
            }
            if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
                input.forward -= 1.0;
            }
            if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
                input.strafe += 1.0;
            }
            if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
                input.strafe -= 1.0;
            }
            input.jump = is_key_down(KeyCode::Space) || self.touch.held(Button::Jump);
            input.sneak = is_key_down(KeyCode::LeftShift) || self.touch.held(Button::Down);
            input.sprint |= is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::R);
            if is_key_pressed(KeyCode::F) {
                self.player.flying = !self.player.flying;
                self.player.vel.y = 0.0;
            }
        }

        // physics in small sub-steps to avoid tunnelling
        let steps = ((self.player.vel.length() * dt) / 0.3).ceil().clamp(1.0, 8.0) as i32;
        for _ in 0..steps {
            self.player.update(&self.world, &input, dt / steps as f32);
        }
        if self.player.pos.y < -30.0 {
            self.player.pos = self.spawn;
            self.player.vel = Vec3::ZERO;
        }

        if self.screen == Screen::Playing {
            self.interact(dt);
        } else {
            self.mining = None;
        }

        self.autosave_timer += dt;
        if self.autosave_timer > 60.0 {
            self.save_quiet();
        }
    }

    fn interact(&mut self, dt: f32) {
        let hit = raycast(&self.world, self.player.eye(), self.player.look_dir(), REACH);
        self.place_cooldown -= dt;

        // with a touch screen the simulated mouse is ignored; on-screen buttons are used instead
        let mouse = !self.touch.active;
        let break_down = (mouse && is_mouse_button_down(MouseButton::Left)) || self.touch.held(Button::Break);
        let place_pressed = (mouse && is_mouse_button_pressed(MouseButton::Right)) || self.touch.pressed(Button::Place);
        let place_down = (mouse && is_mouse_button_down(MouseButton::Right)) || self.touch.held(Button::Place);

        // breaking
        if break_down {
            if let Some(h) = &hit {
                let b = self.world.get(h.block.0, h.block.1, h.block.2);
                let hardness = b.hardness();
                let progress = match self.mining {
                    Some((p, t)) if p == h.block => t + dt,
                    _ => dt,
                };
                if hardness >= 0.0 && progress >= hardness {
                    let (x, y, z) = h.block;
                    self.world.set(x, y, z, Block::Air);
                    if self.world.get(x, y + 1, z).shape() == Shape::Cross {
                        self.world.set(x, y + 1, z, Block::Air);
                    }
                    self.mining = None;
                } else {
                    self.mining = Some((h.block, progress));
                }
            } else {
                self.mining = None;
            }
        } else {
            self.mining = None;
        }

        // placing
        if place_pressed {
            self.place_cooldown = 0.0;
        }
        if place_down && self.place_cooldown <= 0.0 {
            if let Some(h) = &hit {
                let (x, y, z) = h.before;
                let cur = self.world.get(x, y, z);
                let b = self.hotbar[self.selected];
                let replaceable = matches!(cur, Block::Air | Block::Water) || cur.shape() == Shape::Cross;
                let blocked = b.is_solid() && self.player.overlaps_block(x, y, z);
                let below = self.world.get(x, y - 1, z);
                let plant_ok = b.shape() != Shape::Cross || matches!(below, Block::Grass | Block::Dirt | Block::SnowGrass);
                if replaceable && !blocked && plant_ok && (0..CH).contains(&y) {
                    self.world.set(x, y, z, b);
                    self.place_cooldown = 0.22;
                }
            }
        }

        // pick block
        if mouse && is_mouse_button_pressed(MouseButton::Middle) {
            if let Some(h) = &hit {
                let b = self.world.get(h.block.0, h.block.1, h.block.2);
                if b != Block::Bedrock {
                    if let Some(i) = self.hotbar.iter().position(|&x| x == b) {
                        self.selected = i;
                    } else {
                        self.hotbar[self.selected] = b;
                    }
                }
            }
        }
    }

    fn sky(&self) -> (Vec3, f32, [f32; 3]) {
        let a = self.time_of_day * std::f32::consts::TAU;
        let sun_dir = vec3(a.cos(), a.sin(), 0.25).normalize();
        let e = sun_dir.y;
        let t = ((e + 0.15) / 0.4).clamp(0.0, 1.0);
        let daylight = 0.18 + 0.82 * t * t * (3.0 - 2.0 * t);
        let day = vec3(0.50, 0.72, 0.98);
        let night = vec3(0.015, 0.02, 0.06);
        let mut sky = night.lerp(day, (daylight - 0.18) / 0.82);
        let dusk = (1.0 - (e.abs() / 0.25)).clamp(0.0, 1.0);
        sky = sky.lerp(vec3(0.95, 0.5, 0.3), dusk * 0.45);
        (sun_dir, daylight, [sky.x, sky.y, sky.z])
    }

    fn draw_world(&mut self) {
        let (sun_dir, daylight, mut sky) = self.sky();
        let eye = self.player.eye();
        let dir = self.player.look_dir();
        let underwater = self.player.head_in_water;
        let (mut fog_start, mut fog_end) = (
            (self.render_dist - 2) as f32 * CS as f32 * 0.7,
            (self.render_dist - 1) as f32 * CS as f32,
        );
        if underwater {
            sky = [0.06 * daylight, 0.18 * daylight, 0.45 * daylight];
            fog_start = 2.0;
            fog_end = 24.0;
        }
        // Vertical field of view, but never wider than ~100 degrees horizontally:
        // on very wide screens (phones in landscape) a fixed vertical FOV stretches the edges.
        let base_fov: f32 = if self.player.sprinting { 78.0 } else { 70.0 };
        let aspect = screen_width() / screen_height().max(1.0);
        let max_hfov: f32 = if self.player.sprinting { 108.0 } else { 100.0 };
        let fov_cap = 2.0 * ((max_hfov.to_radians() / 2.0).tan() / aspect).atan();
        let fov = base_fov.to_radians().min(fov_cap);
        let cam = Camera3D {
            position: eye,
            target: eye + dir,
            up: Vec3::Y,
            fovy: fov,
            // a tight near/far range keeps depth precise on phones with 16-bit depth buffers
            z_near: 0.1,
            z_far: 400.0,
            ..Default::default()
        };
        let view_proj = cam.matrix();

        {
            let mut gl = unsafe { get_internal_gl() };
            gl.flush();
            let fp = FrameParams {
                view_proj,
                cam: eye,
                fog_color: sky,
                daylight,
                fog_start,
                fog_end,
            };
            self.draw_calls = self.renderer.draw(gl.quad_context, &fp, sky);
        }

        set_camera(&cam);
        // sun and moon
        if !underwater {
            let sun = eye + sun_dir * 300.0;
            draw_cube(sun, vec3(30.0, 30.0, 30.0), None, Color::new(1.0, 0.95, 0.7, 1.0));
            let moon = eye - sun_dir * 300.0;
            draw_cube(moon, vec3(17.0, 17.0, 17.0), None, Color::new(0.78, 0.82, 0.92, 1.0));
        }
        // clouds
        let cloud_y = 112.0;
        let drift = get_time() as f32 * 1.5;
        let cell = 12.0;
        let ccx = ((eye.x - drift) / cell).floor() as i32;
        let ccz = (eye.z / cell).floor() as i32;
        let cseed = self.world.seed ^ 0xC10D;
        let cl = 0.12 + 0.88 * (daylight - 0.18) / 0.82;
        let cloud_col = Color::new(cl, cl, cl * 1.02 + 0.03, 0.8);
        for dz in -14..=14 {
            for dx in -14..=14 {
                let (gx, gz) = (ccx + dx, ccz + dz);
                if noise::hash3(cseed, gx / 3, 0, gz / 3) > 0.55 && noise::hash3(cseed, gx, 1, gz) > 0.25 {
                    let c = vec3(gx as f32 * cell + cell / 2.0 + drift, cloud_y, gz as f32 * cell + cell / 2.0);
                    draw_cube(c, vec3(cell, 3.0, cell), None, cloud_col);
                }
            }
        }

        // targeted block outline and crack overlay
        if self.screen == Screen::Playing {
            if let Some(h) = raycast(&self.world, eye, dir, REACH) {
                let (x, y, z) = h.block;
                let c = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                draw_cube_wires(c, vec3(1.004, 1.004, 1.004), Color::new(0.0, 0.0, 0.0, 0.8));
                if let Some((p, t)) = self.mining {
                    let b = self.world.get(p.0, p.1, p.2);
                    let hard = b.hardness().max(0.01);
                    let stage = ((t / hard) * 8.0).clamp(0.0, 7.0) as u16;
                    draw_crack(&self.atlas_tex, p, tile::CRACK0 + stage);
                }
            }
        }
        set_default_camera();

        if underwater {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.1, 0.25, 0.7, 0.25));
        }
    }

    fn draw_icon(&self, b: Block, x: f32, y: f32, size: f32) {
        let t = b.tiles();
        let tile_id = if b.shape() == Shape::Cube { t[2] } else { t[0] };
        let (u, v, s) = mesher::tile_uv(tile_id);
        let px = atlas::ATLAS as f32;
        draw_texture_ex(
            &self.atlas_tex,
            x,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                source: Some(Rect::new(u * px, v * px, s * px, s * px)),
                ..Default::default()
            },
        );
        if b.shape() == Shape::Cube {
            // a strip of the side texture to suggest a 3D block
            let (u2, v2, s2) = mesher::tile_uv(t[0]);
            draw_texture_ex(
                &self.atlas_tex,
                x,
                y + size * 0.72,
                Color::new(0.75, 0.75, 0.75, 1.0),
                DrawTextureParams {
                    dest_size: Some(vec2(size, size * 0.28)),
                    source: Some(Rect::new(u2 * px, v2 * px, s2 * px, s2 * px * 0.28)),
                    ..Default::default()
                },
            );
        }
    }

    fn draw_hud(&mut self, dt: f32) {
        let (w, h) = (screen_width(), screen_height());
        // crosshair
        if self.screen == Screen::Playing {
            let c = Color::new(1.0, 1.0, 1.0, 0.85);
            draw_rectangle(w / 2.0 - 9.0, h / 2.0 - 1.0, 18.0, 2.0, c);
            draw_rectangle(w / 2.0 - 1.0, h / 2.0 - 9.0, 2.0, 18.0, c);
        }
        // hotbar
        let (x0, y0, slot) = touch::hotbar_layout();
        let pad = slot * 0.16;
        draw_rectangle(x0 - 4.0, y0 - 4.0, slot * 9.0 + 8.0, slot + 8.0, Color::new(0.0, 0.0, 0.0, 0.45));
        for i in 0..9 {
            let x = x0 + i as f32 * slot;
            draw_rectangle_lines(x, y0, slot, slot, 2.0, Color::new(0.6, 0.6, 0.6, 0.8));
            self.draw_icon(self.hotbar[i], x + pad, y0 + pad, slot - pad * 2.0);
            if !self.touch.active {
                text::draw(&format!("{}", i + 1), x + 3.0, y0 + 13.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.6));
            }
        }
        let sx = x0 + self.selected as f32 * slot;
        draw_rectangle_lines(sx - 3.0, y0 - 3.0, slot + 6.0, slot + 6.0, 4.0, WHITE);
        let name = self.hotbar[self.selected].name();
        let tw = text::measure(name, 24).width;
        text::draw(name, w / 2.0 - tw / 2.0, y0 - 14.0, 24.0, WHITE);

        if self.touch.active && self.screen == Screen::Playing {
            self.touch.draw(self.player.flying);
        }

        if let Some((msg, t)) = &mut self.message {
            *t -= dt;
            let a = t.clamp(0.0, 1.0);
            let tw = text::measure(msg.as_str(), 26).width;
            text::draw(msg.as_str(), w / 2.0 - tw / 2.0, 40.0, 26.0, Color::new(1.0, 1.0, 0.6, a));
            if *t <= 0.0 {
                self.message = None;
            }
        }

        if self.show_debug {
            let p = self.player.pos;
            let (cx, cz) = chunk_of(p.x.floor() as i32, p.z.floor() as i32);
            let target = raycast(&self.world, self.player.eye(), self.player.look_dir(), REACH)
                .map(|h| format!("{} в {:?}", self.world.get(h.block.0, h.block.1, h.block.2).name(), h.block))
                .unwrap_or_else(|| "-".into());
            let lines = [
                format!("Kuboria  {} кадр/с", get_fps()),
                format!("XYZ: {:.2} / {:.2} / {:.2}", p.x, p.y, p.z),
                format!("Чанк: {} {}   загружено: {}  секций: {}", cx, cz, self.world.chunks.len(), self.renderer.section_count()),
                format!("Вызовов отрисовки: {}   дальность: {}", self.draw_calls, self.render_dist),
                format!("Время: {:.2}   сид: {}", self.time_of_day, self.world.seed),
                format!("Смотрю на: {}", target),
                format!("Полёт: {}  В воде: {}", if self.player.flying { "да" } else { "нет" }, if self.player.in_water { "да" } else { "нет" }),
            ];
            draw_rectangle(4.0, 4.0, 520.0, lines.len() as f32 * 22.0 + 10.0, Color::new(0.0, 0.0, 0.0, 0.5));
            for (i, l) in lines.iter().enumerate() {
                text::draw(l, 10.0, 24.0 + i as f32 * 22.0, 20.0, WHITE);
            }
        }

        if self.show_help > 0.0 && self.screen == Screen::Playing {
            self.show_help -= dt;
            let lines: &[&str] = if self.touch.active {
                &[
                    "Левая сторона: ходьба (отведи дальше - бег)",
                    "Правая сторона: веди пальцем - обзор",
                    "ЛОМАТЬ - держать, СТАВИТЬ - нажать",
                    "Нажми на ячейку внизу, чтобы выбрать блок",
                ]
            } else {
                &[
                    "WASD - ходьба   Мышь - обзор   Пробел - прыжок   Shift - красться",
                    "Ctrl или R - бег   F - полёт   ЛКМ - ломать   ПКМ - ставить",
                    "1-9, колесо - выбор блока   E - блоки   Esc - меню   F5 - сохранить",
                    "F3 - отладка   +/- - дальность   F1 - скрыть подсказку",
                ]
            };
            let y = if self.show_debug { 200.0 } else { 10.0 };
            let bw = lines.iter().map(|l| text::measure(l, 20).width).fold(0.0, f32::max) + 20.0;
            draw_rectangle(4.0, y, bw, 100.0, Color::new(0.0, 0.0, 0.0, 0.45));
            for (i, l) in lines.iter().enumerate() {
                text::draw(l, 12.0, y + 24.0 + i as f32 * 22.0, 20.0, WHITE);
            }
        }
    }

    /// Returns true if the game should quit.
    fn draw_menus(&mut self) -> bool {
        let (w, h) = (screen_width(), screen_height());
        let (mx, my) = mouse_position();
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        match self.screen {
            Screen::Playing => false,
            Screen::Paused => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
                let title = "Пауза";
                let web = cfg!(target_arch = "wasm32");
                let buttons: &[&str] = if web {
                    &["Продолжить", "Сохранить мир", "Новый мир"]
                } else {
                    &["Продолжить", "Сохранить мир", "Новый мир", "Сохранить и выйти"]
                };
                let bh = (h * 0.11).min(46.0);
                let gap = bh * 1.25;
                let total = gap * buttons.len() as f32;
                let top = (h - total) / 2.0 + bh * 0.4;
                let ts = (bh * 1.0).min(48.0);
                let tw = text::measure(title, ts as u16).width;
                text::draw(title, w / 2.0 - tw / 2.0, top - bh * 0.6, ts, WHITE);
                let mut result = false;
                for (i, label) in buttons.iter().enumerate() {
                    let bw = (w * 0.7).min(320.0);
                    let bx = w / 2.0 - bw / 2.0;
                    let by = top + i as f32 * gap;
                    let hover = mx >= bx && mx <= bx + bw && my >= by && my <= by + bh;
                    draw_rectangle(bx, by, bw, bh, if hover { Color::new(0.45, 0.5, 0.7, 0.95) } else { Color::new(0.25, 0.25, 0.3, 0.95) });
                    draw_rectangle_lines(bx, by, bw, bh, 2.0, Color::new(0.0, 0.0, 0.0, 0.8));
                    let fs = bh * 0.6;
                    let lw = text::measure(label, fs as u16).width;
                    text::draw(label, w / 2.0 - lw / 2.0, by + bh * 0.67, fs, WHITE);
                    if hover && clicked {
                        match i {
                            0 => {
                                self.screen = Screen::Playing;
                                self.set_grab(true);
                            }
                            1 => self.save(),
                            2 => {
                                self.reset_world();
                                self.screen = Screen::Playing;
                                self.set_grab(true);
                            }
                            _ => {
                                self.save();
                                result = true;
                            }
                        }
                    }
                }
                result
            }
            Screen::Inventory => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.5));
                let blocks = Block::placeable();
                let cols = 9;
                let rows = (blocks.len() + cols - 1) / cols;
                let cell = 56.0f32.min((w - 60.0) / cols as f32).min((h - 140.0) / rows as f32);
                let pw = cols as f32 * cell + 30.0;
                let ph = rows as f32 * cell + 100.0;
                let px = w / 2.0 - pw / 2.0;
                let py = (h / 2.0 - ph / 2.0).max(4.0);
                draw_rectangle(px, py, pw, ph, Color::new(0.75, 0.75, 0.78, 0.95));
                draw_rectangle_lines(px, py, pw, ph, 3.0, Color::new(0.2, 0.2, 0.2, 1.0));
                let title = "Блоки - выбери блок для текущей ячейки";
                let tsize = (22.0f32).min(22.0 * (pw - 30.0) / text::measure(title, 22).width);
                text::draw(title, px + 15.0, py + 28.0, tsize, Color::new(0.15, 0.15, 0.15, 1.0));
                // "Done" button
                let (dw, dh) = (120.0, 34.0);
                let (dx, dy) = (px + pw / 2.0 - dw / 2.0, py + ph - dh - 10.0);
                let dhover = mx >= dx && mx <= dx + dw && my >= dy && my <= dy + dh;
                draw_rectangle(dx, dy, dw, dh, if dhover { Color::new(0.45, 0.5, 0.7, 1.0) } else { Color::new(0.3, 0.3, 0.35, 1.0) });
                let dwid = text::measure("Готово", 24).width;
                text::draw("Готово", dx + dw / 2.0 - dwid / 2.0, dy + 24.0, 24.0, WHITE);
                if dhover && clicked {
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
                let mut hover_name = None;
                for (i, b) in blocks.iter().enumerate() {
                    let x = px + 15.0 + (i % cols) as f32 * cell;
                    let y = py + 40.0 + (i / cols) as f32 * cell;
                    let hover = mx >= x && mx <= x + cell && my >= y && my <= y + cell;
                    draw_rectangle(x + 2.0, y + 2.0, cell - 4.0, cell - 4.0, if hover { Color::new(1.0, 1.0, 1.0, 0.6) } else { Color::new(0.45, 0.45, 0.48, 1.0) });
                    self.draw_icon(*b, x + cell * 0.18, y + cell * 0.18, cell * 0.64);
                    if hover {
                        hover_name = Some(b.name());
                        if clicked {
                            self.hotbar[self.selected] = *b;
                            if self.touch.active {
                                // on phones go straight back to the game
                                self.screen = Screen::Playing;
                            }
                        }
                    }
                }
                if let Some(n) = hover_name.filter(|_| !self.touch.active) {
                    draw_rectangle(mx + 12.0, my - 26.0, text::measure(n, 22).width + 12.0, 28.0, Color::new(0.1, 0.05, 0.2, 0.9));
                    text::draw(n, mx + 18.0, my - 6.0, 22.0, WHITE);
                }
                false
            }
        }
    }

    fn reset_world(&mut self) {
        let keys: Vec<(i32, i32)> = self.world.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            self.renderer.remove_chunk(ctx(), cx, cz);
        }
        let seed = noise::hash64(self.world.seed ^ (get_time() * 1e6) as u64);
        self.world = World::new(seed);
        self.spawn = find_spawn(&self.world);
        self.player = Player::new(self.spawn);
        self.time_of_day = 0.08;
        let (pcx, pcz) = chunk_of(self.spawn.x as i32, self.spawn.z as i32);
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.world.load_chunk(pcx + dx, pcz + dz);
            }
        }
        self.message = Some((format!("Новый мир, сид {}", seed), 4.0));
    }
}

fn draw_crack(atlas: &Texture2D, p: (i32, i32, i32), tile_id: u16) {
    let (u0, v0, s) = mesher::tile_uv(tile_id);
    let e = 0.004;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for f in mesher::FACES.iter() {
        let base = vertices.len() as u16;
        for (cu, cv) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
            let c = [
                f.origin[0] + f.u[0] * cu + f.v[0] * cv,
                f.origin[1] + f.u[1] * cu + f.v[1] * cv,
                f.origin[2] + f.u[2] * cu + f.v[2] * cv,
            ];
            let pos = vec3(
                p.0 as f32 + (c[0] as f32 - 0.5) * (1.0 + e) + 0.5,
                p.1 as f32 + (c[1] as f32 - 0.5) * (1.0 + e) + 0.5,
                p.2 as f32 + (c[2] as f32 - 0.5) * (1.0 + e) + 0.5,
            );
            vertices.push(macroquad::models::Vertex::new2(
                pos,
                vec2(u0 + cu as f32 * s, v0 + (1 - cv) as f32 * s),
                WHITE,
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    draw_mesh(&Mesh { vertices, indices, texture: Some(atlas.clone()) });
}

#[macroquad::main(window_conf)]
async fn main() {
    let new_world = std::env::args().any(|a| a == "--new");
    text::init();
    let mut game = Game::new(new_world);
    game.set_grab(true);
    prevent_quit();
    // KUBORIA_SHOT=file.png renders a few seconds, saves a screenshot and exits (for testing)
    let shot = std::env::var("KUBORIA_SHOT").ok();
    let mut frame = 0u32;
    if let Ok(pose) = std::env::var("KUBORIA_POSE") {
        // "dy,yaw,pitch,time" relative to spawn, for automated screenshots
        let v: Vec<f32> = pose.split(',').filter_map(|s| s.parse().ok()).collect();
        if v.len() == 4 {
            game.player.pos.y += v[0];
            game.player.flying = v[0] > 0.0;
            game.player.yaw = v[1];
            game.player.pitch = v[2];
            game.time_of_day = v[3];
            game.show_help = 0.0;
        }
    }

    loop {
        frame += 1;

        let dt = get_frame_time().min(0.05);
        game.time_of_day = (game.time_of_day + dt / DAY_LENGTH).fract();

        game.handle_input(dt);
        game.stream_chunks();
        game.draw_world();
        game.draw_hud(dt);
        let quit = game.draw_menus();
        if let Some(path) = &shot {
            if frame == 240 {
                get_screen_data().export_png(path);
                break;
            }
        }

        if quit || is_quit_requested() {
            if is_quit_requested() {
                game.save();
            }
            break;
        }
        next_frame().await;
    }
}
