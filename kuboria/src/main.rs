//! Kuboria — an original voxel sandbox game written in Rust.

mod atlas;
mod blocks;
mod entity;
mod items;
mod mesher;
mod noise;
mod player;
mod render;
mod save;
mod storage;
mod text;
mod touch;
mod ui;
mod world;

use blocks::{tile, Block, Shape};
use entity::{Entities, Event, MobKind, UpdateCtx};
use items::{block_drops, break_info, craft, recipes, Inventory, Item, Recipe, Slot, Stack};
use macroquad::miniquad::date;
use macroquad::prelude::*;
use player::{raycast, Input, Player};
use render::{FrameParams, Renderer};
use save::{Difficulty, GameMode, PlayerSave};
use touch::TouchControls;
use world::{chunk_of, BlockEntity, Furnace, World, CH, CS, SEA, SECTIONS, SMELT_TIME};

const DAY_LENGTH: f32 = 600.0; // seconds for a full day/night cycle
const REACH: f32 = 5.0;
const ATTACK_REACH: f32 = 3.6;

fn window_conf() -> Conf {
    Conf {
        window_title: "Kuboria".to_owned(),
        window_width: 1280,
        window_height: 720,
        sample_count: if cfg!(any(target_arch = "wasm32", target_os = "android")) { 1 } else { 4 },
        fullscreen: cfg!(target_os = "android"),
        // render at the screen's full resolution (on the web the page caps it by the quality setting)
        high_dpi: cfg!(target_arch = "wasm32") || storage::quality() > 0,
        ..Default::default()
    }
}

type Pos = (i32, i32, i32);

#[derive(PartialEq, Clone, Copy)]
enum Screen {
    Title,
    Worlds,
    NewWorld,
    Playing,
    Paused,
    Inventory,
    Table(Pos),
    Furnace(Pos),
    Chest(Pos),
    Dead,
}

#[derive(Clone, Copy, PartialEq)]
enum SlotRef {
    Inv(usize),
    Craft(usize),
    CraftOut,
    Chest(usize),
    FurnIn,
    FurnFuel,
    FurnOut,
    Palette(Item),
    Armor(usize),
}

struct Mining {
    pos: Pos,
    progress: f32,
    total: f32,
}

struct Game {
    world: World,
    entities: Entities,
    player: Player,
    renderer: Renderer,
    atlas_tex: Texture2D,
    recipes: Vec<Recipe>,
    inv: Inventory,
    selected: usize,
    mode: GameMode,
    difficulty: Difficulty,
    spawn: Vec3,
    screen: Screen,
    /// id of the saved world being played (None on the title screen backdrop)
    world_id: Option<u32>,
    world_name: String,
    /// (id, name, mode) shown on the world list
    world_list: Vec<(u32, String, GameMode)>,
    list_pick: Option<usize>,
    list_scroll: usize,
    confirm_delete: bool,
    new_mode: GameMode,
    new_difficulty: Difficulty,
    time_of_day: f32,
    render_dist: i32,
    show_debug: bool,
    mining: Option<Mining>,
    place_cooldown: f32,
    attack_cooldown: f32,
    eat_cooldown: f32,
    regen_timer: f32,
    drown_timer: f32,
    last_mouse: Vec2,
    message: Option<(String, f32)>,
    draw_calls: usize,
    touch: TouchControls,
    autosave_timer: f32,
    view_proj: Mat4,
    cursor: Slot,
    craft_grid: [Slot; 9],
    one_mode: bool,
    last_space: f64,
    help_timer: f32,
    lava_timer: f32,
    last_w: f64,
    sprint_latch: bool,
    fps_low_timer: f32,
    /// 0 = overworld, 1 = underworld
    dim: u8,
    /// the dimension the player is not in (chunks unloaded, edits kept)
    other_world: Option<World>,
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

fn new_seed() -> u64 {
    noise::hash64((date::now() * 1000.0) as u64 ^ 0x5EED)
}

fn block_color(b: Block) -> Color {
    match b {
        Block::Grass | Block::Leaves | Block::TallGrass | Block::Cactus => Color::new(0.35, 0.6, 0.25, 1.0),
        Block::Dirt | Block::SnowGrass => Color::new(0.5, 0.35, 0.22, 1.0),
        Block::Sand | Block::Sandstone => Color::new(0.85, 0.8, 0.55, 1.0),
        Block::Log | Block::Planks | Block::CraftingTable | Block::Chest => Color::new(0.6, 0.45, 0.28, 1.0),
        Block::Snow | Block::Ice | Block::Glass => Color::new(0.9, 0.95, 1.0, 1.0),
        Block::Brick => Color::new(0.6, 0.3, 0.25, 1.0),
        Block::Obsidian | Block::Altar => Color::new(0.15, 0.1, 0.25, 1.0),
        _ => Color::new(0.5, 0.5, 0.52, 1.0),
    }
}

impl Game {
    fn new() -> Game {
        let atlas = atlas::Atlas::generate();
        let size = atlas::ATLAS as u16;
        let renderer = Renderer::new(ctx(), &atlas.pixels, size);
        let atlas_tex = Texture2D::from_rgba8(size, size, &atlas.pixels);
        atlas_tex.set_filter(FilterMode::Nearest);

        // a fresh random world is the title screen's backdrop; saved worlds open from the world list
        let (world, mut ps) = {
            {
                let w = World::new(new_seed());
                let spawn = find_spawn(&w);
                let ps = PlayerSave {
                    pos: spawn,
                    yaw: 0.0,
                    pitch: -0.15,
                    health: 20.0,
                    hunger: 20.0,
                    spawn,
                    mode: GameMode::Survival,
                    difficulty: Difficulty::Normal,
                    selected: 0,
                    inventory: Inventory::new(),
                    time: 0.1,
                    dim: 0,
                    other: None,
                    name: String::new(),
                };
                (w, ps)
            }
        };
        let other = ps.other.take();
        let mut player = Player::new(ps.pos);
        player.yaw = ps.yaw;
        player.pitch = ps.pitch;
        player.health = ps.health;
        player.hunger = ps.hunger;
        let seed = world.seed;
        let mut g = Game {
            world,
            entities: Entities::new(seed),
            player,
            renderer,
            atlas_tex,
            recipes: recipes(),
            inv: ps.inventory,
            selected: ps.selected as usize,
            mode: ps.mode,
            difficulty: ps.difficulty,
            spawn: ps.spawn,
            screen: Screen::Title,
            world_id: None,
            world_name: String::new(),
            world_list: Vec::new(),
            list_pick: None,
            list_scroll: 0,
            confirm_delete: false,
            new_mode: GameMode::Survival,
            new_difficulty: Difficulty::Normal,
            time_of_day: ps.time,
            render_dist: if cfg!(any(target_arch = "wasm32", target_os = "android")) { 8 } else { 12 },
            show_debug: false,
            mining: None,
            place_cooldown: 0.0,
            attack_cooldown: 0.0,
            eat_cooldown: 0.0,
            regen_timer: 0.0,
            drown_timer: 0.0,
            last_mouse: Vec2::from(ui::mouse()),
            message: None,
            draw_calls: 0,
            touch: TouchControls::default(),
            autosave_timer: 0.0,
            view_proj: Mat4::IDENTITY,
            cursor: None,
            craft_grid: [None; 9],
            one_mode: false,
            last_space: 0.0,
            help_timer: 0.0,
            lava_timer: 0.0,
            last_w: 0.0,
            sprint_latch: false,
            fps_low_timer: 0.0,
            dim: ps.dim,
            other_world: other,
        };
        g.preload();
        g
    }

    fn preload(&mut self) {
        let (pcx, pcz) = chunk_of(self.player.pos.x.floor() as i32, self.player.pos.z.floor() as i32);
        for dz in -2..=2 {
            for dx in -2..=2 {
                if !self.world.is_loaded(pcx + dx, pcz + dz) {
                    self.world.load_chunk(pcx + dx, pcz + dz);
                }
            }
        }
    }

    fn player_save(&self) -> PlayerSave {
        let p = &self.player;
        PlayerSave {
            pos: p.pos,
            yaw: p.yaw,
            pitch: p.pitch,
            health: p.health,
            hunger: p.hunger,
            spawn: self.spawn,
            mode: self.mode,
            difficulty: self.difficulty,
            selected: self.selected as u8,
            inventory: self.inv.clone(),
            time: self.time_of_day,
            dim: self.dim,
            other: None,
            name: self.world_name.clone(),
        }
    }

    fn save(&mut self, show: bool) {
        let Some(id) = self.world_id else { return };
        let data = save::save(&self.world, &self.player_save(), self.other_world.as_ref());
        self.autosave_timer = 0.0;
        let r = storage::save(id, &data);
        if show {
            self.message = Some((
                match r {
                    Ok(()) => format!("Сохранено: {}", storage::location()),
                    Err(e) => format!("Не удалось сохранить: {}", e),
                },
                3.0,
            ));
        }
    }

    fn set_grab(&mut self, grab: bool) {
        // on touch screens there is no cursor to capture
        let grab = grab && !self.touch.active;
        set_cursor_grab(grab);
        show_mouse(!grab);
        self.last_mouse = Vec2::from(ui::mouse());
    }

    fn msg(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), 3.0));
    }

    fn new_world(&mut self, mode: GameMode, difficulty: Difficulty) {
        let keys: Vec<(i32, i32)> = self.world.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            self.renderer.remove_chunk(ctx(), cx, cz);
        }
        let seed = new_seed();
        self.world = World::new(seed);
        self.other_world = None;
        self.dim = 0;
        self.entities = Entities::new(seed);
        self.spawn = find_spawn(&self.world);
        self.player = Player::new(self.spawn);
        self.player.pitch = -0.1;
        self.inv = Inventory::new();
        self.mode = mode;
        self.difficulty = if mode == GameMode::Hardcore { Difficulty::Hard } else { difficulty };
        self.time_of_day = 0.08;
        self.selected = 0;
        self.cursor = None;
        self.craft_grid = [None; 9];
        if mode.creative() {
            for (i, b) in [
                Block::Grass,
                Block::Cobble,
                Block::Planks,
                Block::Log,
                Block::Glass,
                Block::Brick,
                Block::StoneBrick,
                Block::CraftingTable,
                Block::Altar,
            ]
            .into_iter()
            .enumerate()
            {
                self.inv.slots[i] = Some(Stack::new(Item::block(b), 64));
            }
        }
        self.preload();
        let id = storage::list().into_iter().max().unwrap_or(0) + 1;
        self.world_id = Some(id);
        self.world_name = format!("Мир {}", id);
        self.help_timer = 15.0;
        self.save(false);
        self.msg(format!("Новый мир: {}", mode.name()));
    }

    fn refresh_world_list(&mut self) {
        self.world_list = storage::list()
            .into_iter()
            .filter_map(|id| {
                let data = storage::load(id)?;
                let (name, mode) = save::peek(&data)?;
                Some((id, name, mode))
            })
            .collect();
        // newest first
        self.world_list.reverse();
        self.list_pick = if self.world_list.is_empty() { None } else { Some(0) };
        self.list_scroll = 0;
        self.confirm_delete = false;
    }

    /// Opens a saved world. Returns false if it could not be read.
    fn load_world(&mut self, id: u32) -> bool {
        let Some((world, mut ps)) = storage::load(id).and_then(|d| save::load(&d).ok()) else {
            self.msg("Не удалось открыть мир");
            return false;
        };
        self.renderer.clear(ctx());
        self.entities = Entities::new(world.seed ^ (ps.dim as u64 * 7919 + 1));
        self.world = world;
        self.other_world = ps.other.take();
        self.dim = ps.dim;
        self.player = Player::new(ps.pos);
        self.player.yaw = ps.yaw;
        self.player.pitch = ps.pitch;
        self.player.health = ps.health;
        self.player.hunger = ps.hunger;
        self.inv = ps.inventory;
        self.selected = ps.selected as usize;
        self.mode = ps.mode;
        self.difficulty = ps.difficulty;
        self.spawn = ps.spawn;
        self.time_of_day = ps.time;
        self.world_id = Some(id);
        self.world_name = ps.name;
        self.cursor = None;
        self.craft_grid = [None; 9];
        self.mining = None;
        self.preload();
        true
    }

    fn respawn(&mut self) {
        self.player = Player::new(self.spawn);
        self.player.pitch = -0.1;
        self.mining = None;
        self.preload();
        self.screen = Screen::Playing;
        self.set_grab(true);
    }

    fn held(&self) -> Option<Item> {
        self.inv.slots[self.selected].map(|s| s.item)
    }

    // ------------------------------------------------------------ world streaming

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

    // ------------------------------------------------------------ input

    fn screen_ray(&self, p: Vec2) -> Vec3 {
        let inv = self.view_proj.inverse();
        let ndc = vec2(p.x / ui::sw() * 2.0 - 1.0, 1.0 - p.y / ui::sh() * 2.0);
        let a = inv * vec4(ndc.x, ndc.y, -1.0, 1.0);
        let b = inv * vec4(ndc.x, ndc.y, 1.0, 1.0);
        let a = a.truncate() / a.w;
        let b = b.truncate() / b.w;
        (b - a).normalize_or_zero()
    }

    fn open_screen(&mut self, s: Screen) {
        self.screen = s;
        self.mining = None;
        self.set_grab(false);
    }

    fn close_screen(&mut self) {
        // return crafting leftovers and the cursor stack to the inventory
        let mut back: Vec<Stack> = self.craft_grid.iter_mut().filter_map(|s| s.take()).collect();
        if let Some(c) = self.cursor.take() {
            back.push(c);
        }
        for st in back {
            let left = self.inv.add(st);
            if left > 0 {
                let p = self.player.eye();
                self.entities.spawn_drop(p, Stack { count: left, ..st });
            }
        }
        self.screen = Screen::Playing;
        self.set_grab(true);
    }

    fn handle_input(&mut self, dt: f32) {
        let playing = self.screen == Screen::Playing;
        self.touch.update(playing, self.player.flying);

        if self.touch.pause && playing {
            self.screen = Screen::Paused;
            self.save(false);
        }
        if self.touch.inventory && playing {
            self.open_screen(Screen::Inventory);
        }
        if let Some(slot) = self.touch.tapped_slot {
            self.selected = slot;
        }
        if is_key_pressed(KeyCode::Escape) {
            match self.screen {
                Screen::Playing => {
                    self.screen = Screen::Paused;
                    self.set_grab(false);
                    self.save(false);
                }
                Screen::Paused => {
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
                Screen::Inventory | Screen::Table(_) | Screen::Furnace(_) | Screen::Chest(_) => self.close_screen(),
                _ => {}
            }
        }
        if is_key_pressed(KeyCode::E) {
            match self.screen {
                Screen::Playing => self.open_screen(Screen::Inventory),
                Screen::Inventory | Screen::Table(_) | Screen::Furnace(_) | Screen::Chest(_) => self.close_screen(),
                _ => {}
            }
        }
        if is_key_pressed(KeyCode::F3) {
            self.show_debug = !self.show_debug;
        }
        if is_key_pressed(KeyCode::F5) {
            self.save(true);
        }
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
        if playing && wheel != 0.0 {
            let d = if wheel > 0.0 { 8 } else { 1 };
            self.selected = (self.selected + d) % 9;
        }

        let mouse = Vec2::from(ui::mouse());
        let md = mouse - self.last_mouse;
        self.last_mouse = mouse;

        let mut input = Input { forward: 0.0, strafe: 0.0, jump: false, sneak: false, sprint: false };
        if playing {
            let (look, sens) = if self.touch.active { (self.touch.look_delta, 0.0065) } else { (md, 0.0026) };
            self.player.yaw += look.x * sens;
            self.player.pitch = (self.player.pitch - look.y * sens).clamp(-1.55, 1.55);

            input.forward = self.touch.forward;
            input.strafe = self.touch.strafe;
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
            input.jump = is_key_down(KeyCode::Space) || self.touch.jump;
            input.sneak = is_key_down(KeyCode::LeftShift)
                || self.touch.descend
                || (self.touch.sneak_toggle && !self.player.flying);
            // running: Ctrl/R, double tap W, or double tap the forward arrow on a phone
            if is_key_pressed(KeyCode::W) {
                let now = get_time();
                if now - self.last_w < 0.3 {
                    self.sprint_latch = true;
                }
                self.last_w = now;
            }
            if !is_key_down(KeyCode::W) {
                self.sprint_latch = false;
            }
            input.sprint = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::R) || self.sprint_latch || self.touch.sprint;
            // too hungry to run (like 3 food icons or less)
            if !self.mode.creative() && self.player.hunger <= 6.0 {
                input.sprint = false;
            }

            // flying: creative only (F, double space, double tap on jump)
            let mut toggle_fly = is_key_pressed(KeyCode::F) || self.touch.double_jump;
            if is_key_pressed(KeyCode::Space) {
                let now = get_time();
                if now - self.last_space < 0.3 {
                    toggle_fly = true;
                }
                self.last_space = now;
            }
            if toggle_fly && self.mode.creative() {
                self.player.flying = !self.player.flying;
                self.player.vel.y = 0.0;
            }
            if is_key_pressed(KeyCode::Q) {
                self.drop_held();
            }
            if input.jump && self.player.on_ground && !self.player.flying {
                self.player.hunger -= 0.04;
            }
        }

        if matches!(self.screen, Screen::Playing | Screen::Inventory | Screen::Table(_) | Screen::Furnace(_) | Screen::Chest(_)) {
            // physics in small sub-steps to avoid tunnelling
            let steps = ((self.player.vel.length() * dt) / 0.3).ceil().clamp(1.0, 8.0) as i32;
            for _ in 0..steps {
                self.player.update(&self.world, &input, dt / steps as f32);
            }
            if self.player.on_ground && self.player.flying {
                self.player.flying = false;
            }
            if !self.mode.creative() {
                self.player.flying = false;
            }
            if self.player.pos.y < -30.0 {
                if self.mode.creative() {
                    self.player.pos = self.spawn;
                    self.player.vel = Vec3::ZERO;
                } else {
                    self.hurt(1000.0, None);
                }
            }
        }

        if playing {
            self.interact(dt);
        } else {
            self.mining = None;
        }
    }

    fn drop_held(&mut self) {
        if let Some(st) = self.inv.slots[self.selected] {
            self.inv.take_one(self.selected);
            let p = self.player.eye() + self.player.look_dir() * 0.6;
            self.entities.spawn_drop(p, Stack { count: 1, ..st });
        }
    }

    fn interact(&mut self, dt: f32) {
        self.place_cooldown -= dt;
        self.attack_cooldown -= dt;
        self.eat_cooldown -= dt;
        if self.touch.active {
            if let Some(p) = self.touch.tap {
                let dir = self.screen_ray(p);
                self.tap_action(dir);
            }
            match self.touch.hold {
                Some(p) => {
                    let dir = self.screen_ray(p);
                    self.break_step(dir, dt);
                }
                None => self.mining = None,
            }
        } else {
            let dir = self.player.look_dir();
            if is_mouse_button_pressed(MouseButton::Left) && self.try_attack(dir) {
                self.mining = None;
            } else if is_mouse_button_down(MouseButton::Left) {
                self.break_step(dir, dt);
            } else {
                self.mining = None;
            }
            if is_mouse_button_pressed(MouseButton::Right) {
                self.place_cooldown = 0.0;
            }
            if is_mouse_button_down(MouseButton::Right) && self.place_cooldown <= 0.0 {
                self.use_action(dir);
            }
            if is_mouse_button_pressed(MouseButton::Middle) && self.mode.creative() {
                if let Some(h) = raycast(&self.world, self.player.eye(), dir, REACH) {
                    let it = Item::block(self.world.get(h.block.0, h.block.1, h.block.2));
                    self.inv.slots[self.selected] = Some(Stack::new(it, 64));
                }
            }
        }
    }

    /// Hits the mob under the ray if there is one closer than any block. Returns true if a mob was hit.
    fn try_attack(&mut self, dir: Vec3) -> bool {
        let eye = self.player.eye();
        let Some((i, t)) = self.entities.ray_mob(eye, dir, ATTACK_REACH) else { return false };
        if let Some(h) = raycast(&self.world, eye, dir, t) {
            let c = vec3(h.block.0 as f32 + 0.5, h.block.1 as f32 + 0.5, h.block.2 as f32 + 0.5);
            if c.distance(eye) + 0.5 < t {
                return false;
            }
        }
        if self.attack_cooldown > 0.0 {
            return true;
        }
        self.attack_cooldown = 0.35;
        let held = self.held();
        let mut dmg = held.map_or(1.0, |i| i.attack_damage());
        if self.player.vel.y < -1.0 {
            dmg *= 1.5; // critical hit while falling
        }
        let kind = self.entities.mobs[i].kind;
        let died = self.entities.hit_mob(i, dmg, self.player.pos);
        if held.is_some_and(|i| i.as_tool().is_some()) && !self.mode.creative() && self.inv.wear(self.selected) {
            self.msg("Инструмент сломался");
        }
        self.player.hunger -= 0.05;
        if died && kind == MobKind::Guardian {
            self.msg("Древний Страж повержен!");
        }
        true
    }

    fn tap_action(&mut self, dir: Vec3) {
        if !self.try_attack(dir) {
            self.place_cooldown = 0.0;
            self.use_action(dir);
        }
    }

    fn use_action(&mut self, dir: Vec3) {
        let eye = self.player.eye();
        let hit = raycast(&self.world, eye, dir, REACH);
        let sneaking = is_key_down(KeyCode::LeftShift) || self.touch.sneak_toggle;
        if let Some(h) = &hit {
            let b = self.world.get(h.block.0, h.block.1, h.block.2);
            if !sneaking {
                match b {
                    Block::CraftingTable => return self.open_screen(Screen::Table(h.block)),
                    Block::Furnace => {
                        self.world.block_entities.entry(h.block).or_insert_with(|| BlockEntity::Furnace(Furnace::default()));
                        return self.open_screen(Screen::Furnace(h.block));
                    }
                    Block::Chest => {
                        self.world.block_entities.entry(h.block).or_insert_with(|| BlockEntity::Chest(vec![None; 27]));
                        return self.open_screen(Screen::Chest(h.block));
                    }
                    Block::Gate => return self.travel(),
                    Block::Bed => {
                        let (x, y, z) = h.block;
                        self.spawn = vec3(x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5);
                        if self.dim == 1 {
                            self.msg("Здесь не уснуть");
                        } else if self.sky().1 < 0.4 {
                            self.time_of_day = 0.0;
                            self.msg("Доброе утро! Точка возрождения сохранена");
                        } else {
                            self.msg("Спать можно только ночью. Точка возрождения сохранена");
                        }
                        return;
                    }
                    Block::Altar => {
                        if self.entities.boss().is_some() {
                            self.msg("Страж уже пробудился!");
                        } else {
                            let (x, y, z) = h.block;
                            self.world.set(x, y, z, Block::Obsidian);
                            self.entities.summon_boss(vec3(x as f32 + 0.5, y as f32 + 2.0, z as f32 + 0.5));
                            self.msg("Древний Страж пробудился!");
                        }
                        return;
                    }
                    _ => {}
                }
            }
        }
        let held = self.inv.slots[self.selected];
        // eating
        if let Some(food) = held.and_then(|s| s.item.food()) {
            if !self.mode.creative() && self.player.hunger < 19.5 && self.eat_cooldown <= 0.0 {
                self.player.hunger = (self.player.hunger + food as f32).min(20.0);
                self.inv.take_one(self.selected);
                self.eat_cooldown = 0.6;
                self.place_cooldown = 0.6;
                self.entities.burst(eye + dir * 0.5, Color::new(0.8, 0.5, 0.3, 1.0), 6, 2.0);
            }
            return;
        }
        // putting on armor
        if let Some((piece, _)) = held.and_then(|s| s.item.as_armor()) {
            let slot = &mut self.inv.armor[piece as usize];
            let old = *slot;
            *slot = held;
            self.inv.slots[self.selected] = old;
            self.place_cooldown = 0.4;
            return;
        }
        // placing
        let Some(h) = hit else { return };
        let Some(st) = held else { return };
        let Some(b) = st.item.as_block() else { return };
        if !self.mode.can_build() {
            return;
        }
        let (x, y, z) = h.before;
        let cur = self.world.get(x, y, z);
        let replaceable = matches!(cur, Block::Air | Block::Water) || cur.shape() == Shape::Cross;
        let blocked = b.is_solid() && self.player.overlaps_block(x, y, z);
        let mob_blocked = b.is_solid()
            && self.entities.mobs.iter().any(|m| {
                let (hw, hh) = m.kind.size();
                (x as f32) < m.pos.x + hw
                    && x as f32 + 1.0 > m.pos.x - hw
                    && (y as f32) < m.pos.y + hh
                    && y as f32 + 1.0 > m.pos.y
                    && (z as f32) < m.pos.z + hw
                    && z as f32 + 1.0 > m.pos.z - hw
            });
        let below = self.world.get(x, y - 1, z);
        let plant_ok = match b {
            Block::Torch => below.is_solid(),
            _ => b.shape() != Shape::Cross || matches!(below, Block::Grass | Block::Dirt | Block::SnowGrass),
        };
        if b == Block::Water && self.dim == 1 {
            let c = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
            self.entities.burst(c, Color::new(0.9, 0.9, 0.95, 0.8), 14, 3.0);
            self.msg("Вода испарилась");
            if !self.mode.creative() {
                self.inv.take_one(self.selected);
            }
            self.place_cooldown = 0.3;
            return;
        }
        if replaceable && !blocked && !mob_blocked && plant_ok && (0..CH).contains(&y) {
            self.world.set(x, y, z, b);
            match b {
                Block::Chest => {
                    self.world.block_entities.insert((x, y, z), BlockEntity::Chest(vec![None; 27]));
                }
                Block::Furnace => {
                    self.world.block_entities.insert((x, y, z), BlockEntity::Furnace(Furnace::default()));
                }
                _ => {}
            }
            if !self.mode.creative() {
                self.inv.take_one(self.selected);
            }
            self.place_cooldown = 0.22;
        }
    }

    fn break_step(&mut self, dir: Vec3, dt: f32) {
        if !self.mode.can_build() {
            self.mining = None;
            return;
        }
        let Some(h) = raycast(&self.world, self.player.eye(), dir, REACH) else {
            self.mining = None;
            return;
        };
        let b = self.world.get(h.block.0, h.block.1, h.block.2);
        if self.mode.creative() {
            if self.place_cooldown <= 0.0 {
                self.do_break(h.block, false);
                self.place_cooldown = 0.25;
            }
            self.mining = None;
            return;
        }
        let (total, _) = break_info(b, self.held());
        if !total.is_finite() {
            self.mining = None;
            return;
        }
        let progress = match &self.mining {
            Some(m) if m.pos == h.block => m.progress + dt,
            _ => dt,
        };
        if progress >= total {
            self.do_break(h.block, true);
            self.mining = None;
        } else {
            self.mining = Some(Mining { pos: h.block, progress, total });
        }
    }

    fn do_break(&mut self, (x, y, z): Pos, survival: bool) {
        let b = self.world.get(x, y, z);
        let held = self.held();
        self.world.set(x, y, z, Block::Air);
        let center = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
        self.entities.block_burst(center, block_color(b));
        // contents of chests and furnaces spill out
        if let Some(be) = self.world.block_entities.remove(&(x, y, z)) {
            let stacks: Vec<Stack> = match be {
                BlockEntity::Chest(s) => s.into_iter().flatten().collect(),
                BlockEntity::Furnace(f) => [f.input, f.fuel, f.output].into_iter().flatten().collect(),
            };
            for st in stacks {
                self.entities.spawn_drop(center, st);
            }
        }
        if survival {
            let (_, ok) = break_info(b, held);
            if ok {
                let r = self.entities.rand();
                for st in block_drops(b, r) {
                    self.entities.spawn_drop(center, st);
                }
            }
            if held.is_some_and(|i| i.as_tool().is_some()) && self.inv.wear(self.selected) {
                self.msg("Инструмент сломался");
            }
            self.player.hunger -= 0.02;
        }
        // plants on top lose their support
        let above = self.world.get(x, y + 1, z);
        if above.shape() == Shape::Cross || above == Block::Cactus && b == Block::Cactus {
            self.world.set(x, y + 1, z, Block::Air);
            if survival {
                for st in block_drops(above, 1.0) {
                    self.entities.spawn_drop(center + vec3(0.0, 1.0, 0.0), st);
                }
            }
        }
    }

    // ------------------------------------------------------------ dimensions

    /// Goes through the gate to the other dimension.
    fn travel(&mut self) {
        let target = 1 - self.dim;
        self.renderer.clear(ctx());
        let mut next = self.other_world.take().unwrap_or_else(|| World::new_dim(self.world.seed, target));
        next.chunks.clear();
        self.world.chunks.clear();
        let prev = std::mem::replace(&mut self.world, next);
        self.other_world = Some(prev);
        self.dim = target;
        self.entities = Entities::new(self.world.seed ^ (target as u64 * 7919 + 1));
        self.mining = None;
        self.player.vel = Vec3::ZERO;
        self.preload();
        let (x0, z0) = (self.player.pos.x.floor() as i32, self.player.pos.z.floor() as i32);
        let spot = if target == 1 { self.underworld_spot(x0, z0) } else { self.surface_spot(x0, z0) };
        self.player.pos = vec3(spot.0 as f32 + 0.5, spot.1 as f32, spot.2 as f32 + 0.5);
        self.preload();
        // a gate next to the arrival point leads back
        let (gx, gy, gz) = (spot.0 + 2, spot.1, spot.2);
        if !self.world.get(gx, gy - 1, gz).is_solid() {
            self.world.set(gx, gy - 1, gz, if target == 1 { Block::Hellstone } else { Block::Cobble });
        }
        self.world.set(gx, gy, gz, Block::Gate);
        self.world.set(gx, gy + 1, gz, Block::Air);
        self.msg(if target == 1 { "Пекло" } else { "Верхний мир" });
        self.save(false);
    }

    fn underworld_spot(&mut self, x0: i32, z0: i32) -> Pos {
        for r in 0..24 {
            for (dx, dz) in [(r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, -r), (r, -r), (-r, r)] {
                let (x, z) = (x0 + dx, z0 + dz);
                for y in world::UW_LAVA + 2..world::UW_TOP - 4 {
                    let below = self.world.get(x, y - 1, z);
                    if below.is_solid()
                        && self.world.get(x, y, z) == Block::Air
                        && self.world.get(x, y + 1, z) == Block::Air
                        && self.world.get(x + 2, y, z) == Block::Air
                    {
                        return (x, y, z);
                    }
                }
            }
        }
        // nothing found: carve a small room
        let y = 45;
        for dx in -2..=3 {
            for dz in -2..=2 {
                self.world.set(x0 + dx, y - 1, z0 + dz, Block::Hellstone);
                for dy in 0..3 {
                    self.world.set(x0 + dx, y + dy, z0 + dz, Block::Air);
                }
            }
        }
        (x0, y, z0)
    }

    fn surface_spot(&mut self, x0: i32, z0: i32) -> Pos {
        let h = self.world.column_height(x0, z0);
        let h = if h < 0 || h >= CH - 3 { self.world.generator.height(x0, z0) } else { h };
        // standing in the sea is no fun: build a stepping stone on the surface
        let mut y = h;
        while self.world.get(x0, y + 1, z0) == Block::Water {
            y += 1;
        }
        if y > h {
            self.world.set(x0, y, z0, Block::Cobble);
        }
        (x0, y + 1, z0)
    }

    // ------------------------------------------------------------ survival

    fn hurt(&mut self, amount: f32, from: Option<Vec3>) {
        self.hurt_by(amount, from, false);
    }

    /// Damages the player. Armor softens hits from monsters (4% per armor point).
    fn hurt_by(&mut self, mut amount: f32, from: Option<Vec3>, armor: bool) {
        if self.mode.creative() || self.screen == Screen::Dead || self.player.hurt_timer > 0.0 || amount <= 0.0 {
            return;
        }
        if armor {
            let pts = self.inv.armor_points().min(20) as f32;
            amount = (amount * (1.0 - pts * 0.04)).max(0.5);
            if self.inv.wear_armor() {
                self.msg("Броня сломалась");
            }
        }
        self.player.health -= amount;
        self.player.hurt_timer = 0.5;
        if let Some(f) = from {
            let mut d = self.player.pos - f;
            d.y = 0.0;
            self.player.vel += d.normalize_or_zero() * 7.0 + vec3(0.0, 5.0, 0.0);
        }
        if self.player.health <= 0.0 {
            self.die();
        }
    }

    fn die(&mut self) {
        self.player.health = 0.0;
        self.mining = None;
        if matches!(self.screen, Screen::Inventory | Screen::Table(_) | Screen::Furnace(_) | Screen::Chest(_)) {
            self.close_screen();
        }
        if self.mode != GameMode::Hardcore {
            let p = self.player.pos + vec3(0.0, 1.0, 0.0);
            for s in self.inv.slots.iter_mut().chain(self.inv.armor.iter_mut()) {
                if let Some(st) = s.take() {
                    self.entities.spawn_drop(p, st);
                }
            }
        } else {
            // one life: the world is gone
            if let Some(id) = self.world_id.take() {
                storage::delete(id);
            }
        }
        self.screen = Screen::Dead;
        self.set_grab(false);
    }

    fn survival_tick(&mut self, dt: f32) {
        self.player.hurt_timer = (self.player.hurt_timer - dt).max(0.0);
        if self.mode.creative() {
            let p = &mut self.player;
            p.health = 20.0;
            p.hunger = 20.0;
            p.air = 10.0;
            p.landed_fall = 0.0;
            return;
        }
        if self.screen == Screen::Dead {
            return;
        }
        let peaceful = self.difficulty == Difficulty::Peaceful;
        // hunger
        if peaceful {
            self.player.hunger = 20.0;
        } else {
            let rate = if self.player.sprinting { 1.0 / 25.0 } else { 1.0 / 90.0 };
            self.player.hunger = (self.player.hunger - rate * dt).max(0.0);
        }
        self.player.hunger = self.player.hunger.max(0.0);
        self.regen_timer += dt;
        let regen_every = if peaceful { 1.5 } else { 4.0 };
        if self.regen_timer >= regen_every {
            self.regen_timer = 0.0;
            if self.player.health < 20.0 && (self.player.hunger >= 18.0 || peaceful) {
                self.player.health = (self.player.health + 1.0).min(20.0);
                if !peaceful {
                    self.player.hunger -= 0.6;
                }
            } else if self.player.hunger <= 0.0 {
                // starving: easy stops at 5 hearts, normal at half a heart, hard can kill
                let floor = match self.difficulty {
                    Difficulty::Easy => 10.0,
                    Difficulty::Normal => 1.0,
                    _ => 0.0,
                };
                if self.player.health > floor {
                    self.player.hurt_timer = 0.0;
                    self.hurt(1.0, None);
                }
            }
        }
        // falling
        let fall = self.player.landed_fall;
        self.player.landed_fall = 0.0;
        if fall > 3.5 && !self.player.in_water {
            self.player.hurt_timer = 0.0;
            self.hurt((fall - 3.0).floor(), None);
        }
        // lava burns
        if self.player.in_lava || self.player.head_in_lava {
            self.lava_timer += dt;
            if self.lava_timer >= 0.5 {
                self.lava_timer = 0.0;
                self.player.hurt_timer = 0.0;
                self.hurt(4.0, None);
            }
        } else {
            self.lava_timer = 0.4;
        }
        // breath
        if self.player.head_in_water {
            self.player.air -= dt;
            if self.player.air <= 0.0 {
                self.player.air = 0.0;
                self.drown_timer += dt;
                if self.drown_timer >= 1.0 {
                    self.drown_timer = 0.0;
                    self.player.hurt_timer = 0.0;
                    self.hurt(2.0, None);
                }
            }
        } else {
            self.player.air = (self.player.air + dt * 5.0).min(10.0);
            self.drown_timer = 0.0;
        }
    }

    fn world_tick(&mut self, dt: f32, daylight: f32) {
        let ctxu = UpdateCtx {
            dt,
            daylight,
            player_pos: self.player.pos,
            player_targetable: !self.mode.creative() && self.screen != Screen::Dead,
            hostile_spawning: self.difficulty != Difficulty::Peaceful,
            dim: self.dim,
        };
        let events = self.entities.update(&self.world, &ctxu);
        let scale = self.difficulty.damage_scale();
        for e in events {
            match e {
                Event::PlayerHit { damage, from } => self.hurt_by((damage * scale).max(0.5).round(), Some(from), true),
            }
        }
        // pick up items
        if self.screen != Screen::Dead {
            let inv = &mut self.inv;
            self.entities.collect(self.player.pos, |st| inv.add(st));
        }
        // furnaces keep burning
        for be in self.world.block_entities.values_mut() {
            if let BlockEntity::Furnace(f) = be {
                f.tick(dt);
            }
        }
    }

    // ------------------------------------------------------------ rendering

    /// (sun direction, daylight, horizon color, zenith color)
    fn sky(&self) -> (Vec3, f32, [f32; 3], [f32; 3]) {
        let a = self.time_of_day * std::f32::consts::TAU;
        let sun_dir = vec3(a.cos(), a.sin(), 0.25).normalize();
        if self.dim == 1 {
            return (sun_dir, 0.0, [0.30, 0.08, 0.04], [0.10, 0.02, 0.02]);
        }
        let e = sun_dir.y;
        let t = ((e + 0.15) / 0.4).clamp(0.0, 1.0);
        let daylight = 0.18 + 0.82 * t * t * (3.0 - 2.0 * t);
        let k = (daylight - 0.18) / 0.82;
        let horizon = vec3(0.03, 0.04, 0.09).lerp(vec3(0.70, 0.82, 0.98), k);
        let top = vec3(0.005, 0.01, 0.035).lerp(vec3(0.28, 0.5, 0.92), k);
        // warm horizon at sunrise and sunset, brightest on the sun's side
        let dusk = (1.0 - (e.abs() / 0.25)).clamp(0.0, 1.0);
        let horizon = horizon.lerp(vec3(0.98, 0.52, 0.28), dusk * 0.55);
        (sun_dir, daylight, [horizon.x, horizon.y, horizon.z], [top.x, top.y, top.z])
    }

    /// Direction the player is aiming with, if any.
    fn aim(&self) -> Option<Vec3> {
        if self.screen != Screen::Playing {
            return None;
        }
        if self.touch.active {
            self.touch.hold.map(|p| self.screen_ray(p))
        } else {
            Some(self.player.look_dir())
        }
    }

    fn draw_world(&mut self) {
        let (sun_dir, daylight, mut sky, mut sky_top) = self.sky();
        let eye = self.player.eye();
        let dir = self.player.look_dir();
        let underwater = self.player.head_in_water;
        let (mut fog_start, mut fog_end) = (
            (self.render_dist - 2) as f32 * CS as f32 * 0.7,
            (self.render_dist - 1) as f32 * CS as f32,
        );
        fog_start = fog_start.max(fog_end * 0.55);
        if self.dim == 1 {
            fog_end = fog_end.min(96.0);
            fog_start = fog_end * 0.3;
        }
        if underwater || self.player.head_in_lava {
            sky = if self.player.head_in_lava {
                [0.9, 0.3, 0.05]
            } else {
                [0.06 * daylight, 0.18 * daylight, 0.45 * daylight]
            };
            sky_top = sky;
            fog_start = 1.0;
            fog_end = if self.player.head_in_lava { 3.0 } else { 24.0 };
        }
        // Vertical field of view, but never wider than ~100 degrees horizontally:
        // on very wide screens (phones in landscape) a fixed vertical FOV stretches the edges.
        let base_fov: f32 = if self.player.sprinting { 78.0 } else { 70.0 };
        let aspect = ui::sw() / ui::sh().max(1.0);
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
            z_far: (fog_end + 120.0).max(300.0),
            ..Default::default()
        };
        let view_proj = cam.matrix();
        self.view_proj = view_proj;

        {
            let mut gl = unsafe { get_internal_gl() };
            gl.flush();
            let ambient = if self.dim == 1 { [0.30, 0.16, 0.11] } else { [0.045, 0.045, 0.06] };
            let fp = FrameParams {
                view_proj,
                cam: eye,
                time: get_time() as f32,
                fog_color: sky,
                sky_top,
                ambient,
                sun_dir,
                daylight,
                fog_start,
                fog_end,
                underworld: self.dim == 1,
            };
            self.draw_calls = self.renderer.draw(gl.quad_context, &fp);
        }

        set_camera(&cam);
        // clouds
        let cloud_y = 112.0;
        let drift = get_time() as f32 * 1.5;
        let cell = 12.0;
        let ccx = ((eye.x - drift) / cell).floor() as i32;
        let ccz = (eye.z / cell).floor() as i32;
        let cseed = self.world.seed ^ 0xC10D;
        let cl = 0.05 + 0.95 * (daylight - 0.18) / 0.82;
        let cloud_col = Color::new(cl, cl, cl * 1.02 + 0.03, 0.8);
        let cloud_r = if self.dim == 1 { -1 } else { 16 };
        for dz in -cloud_r..=cloud_r {
            for dx in -cloud_r..=cloud_r {
                let (gx, gz) = (ccx + dx, ccz + dz);
                if noise::hash3(cseed, gx / 3, 0, gz / 3) > 0.55 && noise::hash3(cseed, gx, 1, gz) > 0.25 {
                    let c = vec3(gx as f32 * cell + cell / 2.0 + drift, cloud_y, gz as f32 * cell + cell / 2.0);
                    draw_cube(c, vec3(cell, 3.0, cell), None, cloud_col);
                }
            }
        }

        self.entities.draw(&self.world, &self.atlas_tex, daylight, eye);

        // targeted block outline and crack overlay
        if let Some(adir) = self.aim() {
            if let Some(h) = raycast(&self.world, eye, adir, REACH) {
                let (x, y, z) = h.block;
                let c = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                draw_cube_wires(c, vec3(1.004, 1.004, 1.004), Color::new(0.0, 0.0, 0.0, 0.8));
            }
        }
        if let Some(m) = &self.mining {
            let stage = ((m.progress / m.total) * 8.0).clamp(0.0, 7.0) as u16;
            draw_crack(&self.atlas_tex, m.pos, tile::CRACK0 + stage);
        }
        ui::begin_ui();

        if underwater {
            draw_rectangle(0.0, 0.0, ui::sw(), ui::sh(), Color::new(0.1, 0.25, 0.7, 0.25));
        }
        if self.player.hurt_timer > 0.3 && !self.mode.creative() {
            draw_rectangle(0.0, 0.0, ui::sw(), ui::sh(), Color::new(0.8, 0.0, 0.0, 0.25));
        }
    }

    // ------------------------------------------------------------ HUD

    fn draw_hud(&mut self, dt: f32) {
        let (w, h) = (ui::sw(), ui::sh());
        let (x0, y0, slot) = touch::hotbar_layout();
        let playing = self.screen == Screen::Playing;

        if playing && !self.touch.active {
            let c = Color::new(1.0, 1.0, 1.0, 0.85);
            draw_rectangle(w / 2.0 - 9.0, h / 2.0 - 1.0, 18.0, 2.0, c);
            draw_rectangle(w / 2.0 - 1.0, h / 2.0 - 9.0, 2.0, 18.0, c);
        }

        if matches!(self.screen, Screen::Title | Screen::Worlds | Screen::NewWorld) {
            return;
        }

        // boss bar
        if let Some(b) = self.entities.boss() {
            let bw = (w * 0.5).min(420.0);
            let bx = w / 2.0 - bw / 2.0;
            let f = (b.health / MobKind::Guardian.max_health()).clamp(0.0, 1.0);
            ui::centered_text(MobKind::Guardian.name(), w / 2.0, 22.0, 18.0, Color::new(0.6, 1.0, 0.95, 1.0));
            draw_rectangle(bx, 28.0, bw, 8.0, Color::new(0.05, 0.1, 0.1, 0.85));
            draw_rectangle(bx, 28.0, bw * f, 8.0, Color::new(0.3, 0.95, 0.9, 1.0));
            draw_rectangle_lines(bx, 28.0, bw, 8.0, 1.0, BLACK);
        }

        // hotbar
        draw_rectangle(x0 - 3.0, y0 - 3.0, slot * 9.0 + 6.0, slot + 6.0, Color::new(0.05, 0.05, 0.05, 0.8));
        for i in 0..9 {
            let r = Rect::new(x0 + i as f32 * slot + 1.0, y0 + 1.0, slot - 2.0, slot - 2.0);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.35, 0.35, 0.35, 0.55));
            if let Some(st) = &self.inv.slots[i] {
                ui::draw_stack(&self.atlas_tex, st, r);
            }
        }
        let sx = x0 + self.selected as f32 * slot;
        draw_rectangle_lines(sx - 2.0, y0 - 2.0, slot + 4.0, slot + 4.0, 4.0, WHITE);
        if self.touch.active {
            let r = touch::more_button_rect();
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.05, 0.05, 0.05, 0.8));
            for k in 0..3 {
                draw_circle(r.x + r.w * (0.28 + k as f32 * 0.22), r.y + r.h / 2.0, r.w * 0.07, WHITE);
            }
        }

        // health, hunger and air
        if !self.mode.creative() {
            let icon = (slot * 0.42).clamp(12.0, 18.0);
            let yy = y0 - icon - 4.0;
            let px = atlas::ATLAS as f32;
            let draw_icon = |t: u16, x: f32, y: f32| {
                let (u, v, s) = mesher::tile_uv(t);
                draw_texture_ex(
                    &self.atlas_tex,
                    x,
                    y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(icon, icon)),
                        source: Some(Rect::new(u * px, v * px, s * px, s * px)),
                        ..Default::default()
                    },
                );
            };
            let shake = if self.player.health <= 4.0 { ((get_time() * 30.0).sin() * 1.5) as f32 } else { 0.0 };
            let hp = self.player.health.max(0.0).ceil() as i32;
            for i in 0..10 {
                let t = if hp >= (i + 1) * 2 {
                    tile::HEART_FULL
                } else if hp == i * 2 + 1 {
                    tile::HEART_HALF
                } else {
                    tile::HEART_EMPTY
                };
                draw_icon(t, x0 + i as f32 * (icon - 1.0), yy + if i % 2 == 0 { shake } else { -shake });
            }
            let pts = self.inv.armor_points() as i32;
            if pts > 0 {
                for i in 0..10 {
                    let t = if pts > i * 2 { tile::ARMOR_ICON } else { tile::ARMOR_EMPTY };
                    draw_icon(t, x0 + i as f32 * (icon - 1.0), yy - icon - 2.0);
                }
            }
            let food = self.player.hunger.max(0.0).ceil() as i32;
            for i in 0..10 {
                let t = if food >= (i + 1) * 2 {
                    tile::FOOD_FULL
                } else if food == i * 2 + 1 {
                    tile::FOOD_HALF
                } else {
                    tile::FOOD_EMPTY
                };
                draw_icon(t, x0 + slot * 9.0 - (i + 1) as f32 * (icon - 1.0), yy);
            }
            if self.player.head_in_water || self.player.air < 10.0 {
                let n = (self.player.air.ceil() as i32).clamp(0, 10);
                for i in 0..n {
                    draw_icon(tile::BUBBLE, x0 + slot * 9.0 - (i + 1) as f32 * (icon - 1.0), yy - icon - 2.0);
                }
            }
        }

        if playing {
            if let Some(st) = self.inv.slots[self.selected] {
                let name = st.item.name();
                let iy = if self.mode.creative() { y0 - 10.0 } else { y0 - slot * 0.42 - 16.0 };
                ui::centered_text(&name, w / 2.0, iy, 18.0, WHITE);
            }
            if self.touch.active {
                let prog = self.mining.as_ref().zip(self.touch.hold).map(|(m, p)| (p, m.progress / m.total));
                self.touch.draw(self.player.flying, prog);
            }
        }

        if let Some((msg, t)) = &mut self.message {
            *t -= dt;
            let a = t.clamp(0.0, 1.0);
            ui::centered_text(msg.as_str(), w / 2.0, h * 0.3, 22.0, Color::new(1.0, 1.0, 0.6, a));
            if *t <= 0.0 {
                self.message = None;
            }
        }

        if self.help_timer > 0.0 && playing {
            self.help_timer -= dt;
            let lines: &[&str] = if self.touch.active {
                &[
                    "Стрелки - ходьба, 2 раза вперёд - бег, кружок - присесть",
                    "Веди пальцем - обзор, нажми - ударить/поставить",
                    "Держи палец на блоке - сломать",
                    "Кнопка ... - инвентарь и крафт",
                ]
            } else {
                &[
                    "WASD - ходьба, 2 раза W или Ctrl - бег, Пробел - прыжок, Shift - присесть",
                    "ЛКМ - ударить/ломать, ПКМ - поставить/использовать/есть",
                    "E - инвентарь, Q - выбросить, Esc - меню",
                    "В творческом: двойной пробел - полёт",
                ]
            };
            let a = self.help_timer.min(1.0);
            for (i, l) in lines.iter().enumerate() {
                ui::shadow_text(l, 10.0, 22.0 + i as f32 * 20.0, 17.0, Color::new(1.0, 1.0, 1.0, a));
            }
        }

        if self.show_debug {
            let p = self.player.pos;
            let (cx, cz) = chunk_of(p.x.floor() as i32, p.z.floor() as i32);
            let lines = [
                format!("Kuboria  {} кадр/с", get_fps()),
                format!("XYZ: {:.1} / {:.1} / {:.1}   чанк {} {}", p.x, p.y, p.z, cx, cz),
                format!("Мобов: {}  предметов: {}", self.entities.mobs.len(), self.entities.drops.len()),
                format!("Секций: {}  вызовов: {}  сид: {}", self.renderer.section_count(), self.draw_calls, self.world.seed),
            ];
            draw_rectangle(4.0, 100.0, 460.0, lines.len() as f32 * 20.0 + 8.0, Color::new(0.0, 0.0, 0.0, 0.5));
            for (i, l) in lines.iter().enumerate() {
                text::draw(l, 10.0, 118.0 + i as f32 * 20.0, 17.0, WHITE);
            }
        }
    }

    // ------------------------------------------------------------ menus

    fn menu_button_layout(&self, n: usize) -> (f32, f32, f32, f32) {
        let (w, h) = (ui::sw(), ui::sh());
        let bh = (h * 0.1).clamp(28.0, 44.0);
        let gap = bh * 1.22;
        let bw = (w * 0.6).min(360.0);
        let top = (h - gap * n as f32) / 2.0 + bh * 0.5;
        (w / 2.0 - bw / 2.0, top, bw, bh)
    }

    /// Returns true if the game should quit.
    fn draw_menus(&mut self) -> bool {
        let (w, h) = (ui::sw(), ui::sh());
        match self.screen {
            Screen::Title => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.35));
                let ts = (h * 0.14).min(72.0);
                ui::centered_text("KUBORIA", w / 2.0, h * 0.2 + ts * 0.5, ts, Color::new(0.95, 0.92, 0.8, 1.0));
                ui::centered_text("мир из блоков", w / 2.0, h * 0.2 + ts * 0.95, ts * 0.3, Color::new(1.0, 0.9, 0.3, 1.0));
                let web = cfg!(any(target_arch = "wasm32", target_os = "android"));
                let n = if web { 1 } else { 2 };
                let (bx, top, bw, bh) = self.menu_button_layout(n);
                let top = top.max(h * 0.2 + ts * 1.3);
                let gap = bh * 1.22;
                if ui::button(Rect::new(bx, top, bw, bh), "Играть", true) {
                    self.refresh_world_list();
                    self.screen = if self.world_list.is_empty() { Screen::NewWorld } else { Screen::Worlds };
                }
                if !web && ui::button(Rect::new(bx, top + gap, bw, bh), "Выход", true) {
                    return true;
                }
                false
            }
            Screen::Worlds => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.6));
                let (bx, _, bw, bh) = self.menu_button_layout(6);
                let gap = bh * 1.12;
                ui::centered_text("Мои миры", w / 2.0, bh * 0.9, bh * 0.65, WHITE);
                // rows that fit between the title and the bottom buttons
                let list_top = bh * 1.3;
                let list_bottom = h - bh * 2.6;
                let rows = (((list_bottom - list_top) / gap).floor() as usize).max(1);
                let total = self.world_list.len();
                self.list_scroll = self.list_scroll.min(total.saturating_sub(rows));
                let arrow_w = bh;
                for row in 0..rows.min(total) {
                    let i = self.list_scroll + row;
                    let (_, name, mode) = &self.world_list[i];
                    let label = format!("{}   ·   {}", name, mode.name());
                    let label = if self.list_pick == Some(i) { format!("> {} <", label) } else { label };
                    let r = Rect::new(bx, list_top + row as f32 * gap, bw - arrow_w - 6.0, bh);
                    if ui::button(r, &label, true) {
                        if self.list_pick == Some(i) {
                            // second tap on the same world opens it
                            let id = self.world_list[i].0;
                            if self.load_world(id) {
                                self.screen = Screen::Playing;
                                self.help_timer = 10.0;
                                self.set_grab(true);
                            }
                            return false;
                        }
                        self.list_pick = Some(i);
                        self.confirm_delete = false;
                    }
                }
                let ax = bx + bw - arrow_w;
                if ui::button(Rect::new(ax, list_top, arrow_w, bh), "^", self.list_scroll > 0) {
                    self.list_scroll -= 1;
                }
                let can_down = self.list_scroll + rows < total;
                if ui::button(Rect::new(ax, list_top + gap, arrow_w, bh), "v", can_down) {
                    self.list_scroll += 1;
                }
                let by = h - bh * 2.4;
                let third = (bw - 16.0) / 3.0;
                let picked = self.list_pick.filter(|&i| i < total);
                if ui::button(Rect::new(bx, by, third, bh), "Играть", picked.is_some()) {
                    let id = self.world_list[picked.unwrap()].0;
                    if self.load_world(id) {
                        self.screen = Screen::Playing;
                        self.help_timer = 10.0;
                        self.set_grab(true);
                    }
                    return false;
                }
                if ui::button(Rect::new(bx + third + 8.0, by, third, bh), "Новый мир", true) {
                    self.screen = Screen::NewWorld;
                }
                let del_label = if self.confirm_delete { "Точно удалить?" } else { "Удалить" };
                if ui::button(Rect::new(bx + (third + 8.0) * 2.0, by, third, bh), del_label, picked.is_some()) {
                    if self.confirm_delete {
                        let id = self.world_list[picked.unwrap()].0;
                        storage::delete(id);
                        if self.world_id == Some(id) {
                            self.world_id = None;
                        }
                        self.refresh_world_list();
                        self.msg("Мир удалён");
                    } else {
                        self.confirm_delete = true;
                    }
                }
                if ui::button(Rect::new(bx, by + bh * 1.15, bw, bh), "Назад", true) {
                    self.screen = Screen::Title;
                }
                false
            }
            Screen::NewWorld => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
                let (bx, _, bw, bh) = self.menu_button_layout(7);
                let gap = bh * 1.15;
                let mut y = (h - gap * 6.2) / 2.0;
                ui::centered_text("Новый мир", w / 2.0, y + bh * 0.3, bh * 0.7, WHITE);
                y += bh * 0.7;
                let modes = [GameMode::Survival, GameMode::Creative, GameMode::Adventure, GameMode::Hardcore];
                let half = (bw - 8.0) / 2.0;
                for (i, m) in modes.iter().enumerate() {
                    let r = Rect::new(bx + (i % 2) as f32 * (half + 8.0), y + (i / 2) as f32 * gap, half, bh);
                    let label = if self.new_mode == *m { format!("> {} <", m.name()) } else { m.name().to_string() };
                    if ui::button(r, &label, true) {
                        self.new_mode = *m;
                    }
                }
                y += gap * 2.0;
                let ds = (bh * 0.42).min(17.0);
                ui::centered_text(self.new_mode.description(), w / 2.0, y + ds, ds, Color::new(0.85, 0.85, 0.85, 1.0));
                y += ds * 1.8;
                let hc = self.new_mode == GameMode::Hardcore;
                let diff = if hc { Difficulty::Hard } else { self.new_difficulty };
                if ui::button(Rect::new(bx, y, bw, bh), &format!("Сложность: {}", diff.name()), !hc) {
                    self.new_difficulty = self.new_difficulty.next();
                }
                y += gap;
                if ui::button(Rect::new(bx, y, half, bh), "Назад", true) {
                    self.refresh_world_list();
                    self.screen = if self.world_list.is_empty() { Screen::Title } else { Screen::Worlds };
                }
                if ui::button(Rect::new(bx + half + 8.0, y, half, bh), "Создать мир", true) {
                    self.new_world(self.new_mode, self.new_difficulty);
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
                false
            }
            Screen::Paused => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
                let (bx, top, bw, bh) = self.menu_button_layout(5);
                let gap = bh * 1.22;
                let half = (bw - 8.0) / 2.0;
                ui::centered_text(&self.world_name, w / 2.0, top - bh * 0.4, bh * 0.7, WHITE);
                if ui::button(Rect::new(bx, top, bw, bh), "Продолжить", true) {
                    self.screen = Screen::Playing;
                    self.set_grab(true);
                }
                // game mode can be switched right in the world (hardcore stays hardcore)
                let hc = self.mode == GameMode::Hardcore;
                if ui::button(Rect::new(bx, top + gap, half, bh), &format!("Режим: {}", self.mode.name()), !hc) {
                    self.mode = match self.mode {
                        GameMode::Survival => GameMode::Creative,
                        GameMode::Creative => GameMode::Adventure,
                        _ => GameMode::Survival,
                    };
                    if !self.mode.creative() {
                        self.player.flying = false;
                    }
                    self.msg(format!("Режим игры: {}", self.mode.name()));
                }
                if ui::button(Rect::new(bx + half + 8.0, top + gap, half, bh), &format!("Сложность: {}", self.difficulty.name()), !hc) {
                    self.difficulty = self.difficulty.next();
                }
                let max_rd = if cfg!(any(target_arch = "wasm32", target_os = "android")) { 16 } else { 24 };
                let rd = ui::slider(
                    Rect::new(bx, top + gap * 2.0, bw, bh),
                    &format!("Дальность прорисовки: {}", self.render_dist),
                    self.render_dist,
                    3,
                    max_rd,
                );
                if rd != self.render_dist {
                    self.render_dist = rd;
                    self.fps_low_timer = 0.0;
                }
                let q = storage::quality();
                let qn = ["Обычная", "Высокая", "Ультра"][q as usize];
                if ui::button(Rect::new(bx, top + gap * 3.0, half, bh), &format!("Графика: {}", qn), true) {
                    storage::set_quality((q + 1) % 3);
                    self.msg("Графика сменится после перезапуска игры");
                }
                if ui::button(Rect::new(bx + half + 8.0, top + gap * 3.0, half, bh), "Сохранить", true) {
                    self.save(true);
                }
                if ui::button(Rect::new(bx, top + gap * 4.0, bw, bh), "Сохранить и выйти в меню", true) {
                    self.save(false);
                    self.screen = Screen::Title;
                }
                false
            }
            Screen::Dead => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.5, 0.0, 0.0, 0.45));
                let (bx, top, bw, bh) = self.menu_button_layout(3);
                let gap = bh * 1.22;
                ui::centered_text("Вы погибли!", w / 2.0, top - bh * 0.6, bh * 1.1, WHITE);
                if self.mode == GameMode::Hardcore {
                    ui::centered_text("В хардкоре только одна жизнь. Мир удалён.", w / 2.0, top + bh * 0.2, bh * 0.45, WHITE);
                    if ui::button(Rect::new(bx, top + gap, bw, bh), "Новый мир", true) {
                        self.screen = Screen::NewWorld;
                    }
                } else {
                    if ui::button(Rect::new(bx, top + gap * 0.5, bw, bh), "Возродиться", true) {
                        self.respawn();
                    }
                    if ui::button(Rect::new(bx, top + gap * 1.5, bw, bh), "Выйти в меню", true) {
                        self.player.health = 20.0;
                        self.player.hunger = 20.0;
                        self.player.pos = self.spawn;
                        self.save(false);
                        self.screen = Screen::Title;
                    }
                }
                false
            }
            Screen::Inventory | Screen::Table(_) | Screen::Furnace(_) | Screen::Chest(_) => {
                self.container_screen();
                false
            }
            Screen::Playing => false,
        }
    }

    // ------------------------------------------------------------ inventory screens

    fn get_slot(&self, r: SlotRef) -> Slot {
        match r {
            SlotRef::Inv(i) => self.inv.slots[i],
            SlotRef::Armor(i) => self.inv.armor[i],
            SlotRef::Craft(i) => self.craft_grid[i],
            SlotRef::Chest(i) => match self.screen {
                Screen::Chest(p) => match self.world.block_entities.get(&p) {
                    Some(BlockEntity::Chest(s)) => s[i],
                    _ => None,
                },
                _ => None,
            },
            SlotRef::FurnIn | SlotRef::FurnFuel | SlotRef::FurnOut => match self.screen {
                Screen::Furnace(p) => match self.world.block_entities.get(&p) {
                    Some(BlockEntity::Furnace(f)) => match r {
                        SlotRef::FurnIn => f.input,
                        SlotRef::FurnFuel => f.fuel,
                        _ => f.output,
                    },
                    _ => None,
                },
                _ => None,
            },
            SlotRef::CraftOut => self.craft_result(),
            SlotRef::Palette(i) => Some(Stack::new(i, i.max_stack())),
        }
    }

    fn set_slot(&mut self, r: SlotRef, v: Slot) {
        match r {
            SlotRef::Inv(i) => self.inv.slots[i] = v,
            SlotRef::Armor(i) => self.inv.armor[i] = v,
            SlotRef::Craft(i) => self.craft_grid[i] = v,
            SlotRef::Chest(i) => {
                if let Screen::Chest(p) = self.screen {
                    if let Some(BlockEntity::Chest(s)) = self.world.block_entities.get_mut(&p) {
                        s[i] = v;
                    }
                }
            }
            SlotRef::FurnIn | SlotRef::FurnFuel | SlotRef::FurnOut => {
                if let Screen::Furnace(p) = self.screen {
                    if let Some(BlockEntity::Furnace(f)) = self.world.block_entities.get_mut(&p) {
                        match r {
                            SlotRef::FurnIn => f.input = v,
                            SlotRef::FurnFuel => f.fuel = v,
                            _ => f.output = v,
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn grid_size(&self) -> usize {
        if matches!(self.screen, Screen::Table(_)) { 3 } else { 2 }
    }

    fn craft_result(&self) -> Option<Stack> {
        let n = self.grid_size();
        craft(&self.craft_grid[..n * n], n, &self.recipes)
    }

    fn click_slot(&mut self, r: SlotRef, alt: bool) {
        match r {
            SlotRef::Palette(item) => {
                if self.cursor.is_some() {
                    self.cursor = None; // creative: clicking the palette deletes the held stack
                } else {
                    let n = if alt { 1 } else { item.max_stack() };
                    self.cursor = Some(Stack::new(item, n));
                }
            }
            SlotRef::CraftOut => {
                let Some(res) = self.craft_result() else { return };
                match &mut self.cursor {
                    None => self.cursor = Some(res),
                    Some(c) if c.item == res.item && c.count as u16 + res.count as u16 <= c.item.max_stack() as u16 => {
                        c.count += res.count
                    }
                    _ => return,
                }
                let n = self.grid_size();
                for i in 0..n * n {
                    if let Some(s) = &mut self.craft_grid[i] {
                        s.count -= 1;
                        if s.count == 0 {
                            self.craft_grid[i] = None;
                        }
                    }
                }
            }
            SlotRef::FurnOut => {
                let s = self.get_slot(r);
                match (self.cursor, s) {
                    (None, Some(st)) => {
                        self.cursor = Some(st);
                        self.set_slot(r, None);
                    }
                    (Some(mut c), Some(st)) if c.item == st.item => {
                        let room = c.item.max_stack() - c.count;
                        let n = room.min(st.count);
                        c.count += n;
                        self.cursor = Some(c);
                        let left = st.count - n;
                        self.set_slot(r, if left == 0 { None } else { Some(Stack { count: left, ..st }) });
                    }
                    _ => {}
                }
            }
            _ => {
                // armor slots only take the matching piece
                if let (SlotRef::Armor(i), Some(c)) = (r, self.cursor) {
                    if c.item.as_armor().map(|a| a.0 as usize) != Some(i) {
                        return;
                    }
                }
                let s = self.get_slot(r);
                match (self.cursor, s) {
                    (None, None) => {}
                    (None, Some(st)) => {
                        if alt && st.count > 1 {
                            let take = (st.count + 1) / 2;
                            self.cursor = Some(Stack { count: take, ..st });
                            self.set_slot(r, Some(Stack { count: st.count - take, ..st }));
                        } else {
                            self.cursor = Some(st);
                            self.set_slot(r, None);
                        }
                    }
                    (Some(c), None) => {
                        if alt && c.count > 1 {
                            self.set_slot(r, Some(Stack { count: 1, ..c }));
                            self.cursor = Some(Stack { count: c.count - 1, ..c });
                        } else {
                            self.set_slot(r, Some(c));
                            self.cursor = None;
                        }
                    }
                    (Some(c), Some(st)) => {
                        if c.item == st.item && st.item.max_stack() > 1 {
                            let room = st.item.max_stack() - st.count;
                            let n = if alt { 1.min(room) } else { room.min(c.count) };
                            self.set_slot(r, Some(Stack { count: st.count + n, ..st }));
                            let left = c.count - n;
                            self.cursor = if left == 0 { None } else { Some(Stack { count: left, ..c }) };
                        } else {
                            self.set_slot(r, Some(c));
                            self.cursor = Some(st);
                        }
                    }
                }
            }
        }
    }

    fn container_screen(&mut self) {
        let (w, h) = (ui::sw(), ui::sh());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.45));
        let creative_inv = self.mode.creative() && self.screen == Screen::Inventory;
        let palette = if creative_inv { Item::creative_list() } else { Vec::new() };
        let cols = if creative_inv { 12 } else { 9 };
        let top_rows: f32 = match self.screen {
            Screen::Inventory if creative_inv => ((palette.len() + cols - 1) / cols) as f32,
            Screen::Inventory => 4.0,
            _ => 3.0,
        };
        let bottom_rows = if creative_inv { 1.0 } else { 4.3 };
        let total_rows = top_rows + bottom_rows + 1.6;
        let cell = 44.0f32.min((w - 40.0) / cols as f32).min((h - 16.0) / total_rows);
        let pad = cell * 0.35;
        let pw = cols as f32 * cell + pad * 2.0;
        let ph = total_rows * cell + pad;
        let px = w / 2.0 - pw / 2.0;
        let py = (h / 2.0 - ph / 2.0).max(4.0);
        ui::panel(Rect::new(px, py, pw, ph));

        let title = match self.screen {
            Screen::Inventory if creative_inv => "Творческий режим",
            Screen::Inventory => "Создание",
            Screen::Table(_) => "Верстак",
            Screen::Furnace(_) => "Печь",
            Screen::Chest(_) => "Сундук",
            _ => "",
        };
        let ts = (cell * 0.45).min(20.0);
        text::draw(title, px + pad, py + pad + ts * 0.6, ts, ui::PANEL_TEXT);
        let close = Rect::new(px + pw - cell * 0.8 - 6.0, py + 6.0, cell * 0.8, cell * 0.6);
        let mut slots: Vec<(Rect, SlotRef)> = Vec::new();
        let top_y = py + pad + cell * 0.7;
        let gx = px + pad;

        match self.screen {
            Screen::Inventory if creative_inv => {
                for (i, it) in palette.iter().enumerate() {
                    let r = Rect::new(gx + (i % cols) as f32 * cell, top_y + (i / cols) as f32 * cell, cell, cell);
                    slots.push((r, SlotRef::Palette(*it)));
                }
                let hy = top_y + top_rows * cell + cell * 0.3;
                let hx = px + pw / 2.0 - cell * 4.5;
                for i in 0..9 {
                    slots.push((Rect::new(hx + i as f32 * cell, hy, cell, cell), SlotRef::Inv(i)));
                }
            }
            _ => {
                let n = match self.screen {
                    Screen::Inventory => 2,
                    Screen::Table(_) => 3,
                    _ => 0,
                };
                if self.screen == Screen::Inventory {
                    for i in 0..4 {
                        slots.push((Rect::new(gx, top_y + i as f32 * cell, cell, cell), SlotRef::Armor(i)));
                    }
                    let pts = self.inv.armor_points();
                    let ts2 = (cell * 0.36).min(16.0);
                    text::draw(&format!("Броня: {}", pts), gx + cell * 1.25, top_y + cell * 3.6, ts2, ui::PANEL_TEXT);
                }
                if n > 0 {
                    let cx = px + pw / 2.0 - (n as f32 + 2.5) * cell / 2.0 + if n == 2 { cell } else { 0.0 };
                    for i in 0..n * n {
                        let r = Rect::new(cx + (i % n) as f32 * cell, top_y + (i / n) as f32 * cell, cell, cell);
                        slots.push((r, SlotRef::Craft(i)));
                    }
                    let ay = top_y + (n as f32 * cell) / 2.0;
                    let ax = cx + n as f32 * cell + cell * 0.2;
                    draw_triangle(vec2(ax + cell * 0.6, ay), vec2(ax, ay - cell * 0.25), vec2(ax, ay + cell * 0.25), ui::PANEL_TEXT);
                    let out = Rect::new(ax + cell * 0.9, ay - cell * 0.6, cell * 1.2, cell * 1.2);
                    slots.push((out, SlotRef::CraftOut));
                }
                if let Screen::Furnace(p) = self.screen {
                    let cx = px + pw / 2.0 - cell * 2.0;
                    slots.push((Rect::new(cx, top_y, cell, cell), SlotRef::FurnIn));
                    slots.push((Rect::new(cx, top_y + cell * 2.0, cell, cell), SlotRef::FurnFuel));
                    let out = Rect::new(cx + cell * 2.8, top_y + cell * 0.9, cell * 1.2, cell * 1.2);
                    slots.push((out, SlotRef::FurnOut));
                    if let Some(BlockEntity::Furnace(f)) = self.world.block_entities.get(&p) {
                        // flame (fuel left) and arrow (progress)
                        let fl = if f.burn_max > 0.0 { (f.burn / f.burn_max).clamp(0.0, 1.0) } else { 0.0 };
                        let fr = Rect::new(cx + cell * 0.25, top_y + cell * 1.15, cell * 0.5, cell * 0.7);
                        draw_rectangle(fr.x, fr.y, fr.w, fr.h, Color::new(0.4, 0.38, 0.36, 1.0));
                        draw_rectangle(fr.x, fr.y + fr.h * (1.0 - fl), fr.w, fr.h * fl, Color::new(1.0, 0.55, 0.1, 1.0));
                        let ax = cx + cell * 1.2;
                        let ay = top_y + cell * 1.5;
                        let pr = (f.progress / SMELT_TIME).clamp(0.0, 1.0);
                        draw_rectangle(ax, ay - cell * 0.12, cell * 1.3, cell * 0.24, Color::new(0.4, 0.38, 0.36, 1.0));
                        draw_rectangle(ax, ay - cell * 0.12, cell * 1.3 * pr, cell * 0.24, WHITE);
                    }
                }
                if let Screen::Chest(_) = self.screen {
                    for i in 0..27 {
                        let r = Rect::new(gx + (i % 9) as f32 * cell, top_y + (i / 9) as f32 * cell, cell, cell);
                        slots.push((r, SlotRef::Chest(i)));
                    }
                }
                let iy = top_y + top_rows * cell + cell * 0.3;
                for i in 0..27 {
                    let r = Rect::new(gx + (i % 9) as f32 * cell, iy + (i / 9) as f32 * cell, cell, cell);
                    slots.push((r, SlotRef::Inv(9 + i)));
                }
                let hy = iy + 3.0 * cell + cell * 0.3;
                for i in 0..9 {
                    slots.push((Rect::new(gx + i as f32 * cell, hy, cell, cell), SlotRef::Inv(i)));
                }
            }
        }

        // draw slots
        let mut hovered: Option<SlotRef> = None;
        for (r, sr) in &slots {
            let inner = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0);
            let over = ui::mouse_in(*r);
            ui::slot_bg(inner, over && !self.touch.active);
            if over {
                hovered = Some(*sr);
            }
            if let Some(st) = self.get_slot(*sr) {
                ui::draw_stack(&self.atlas_tex, &st, inner);
            } else if let SlotRef::Armor(i) = sr {
                let pad = inner.w * 0.15;
                ui::draw_icon_tinted(
                    &self.atlas_tex,
                    tile::ARMOR + *i as u16 * 4 + 1,
                    Rect::new(inner.x + pad, inner.y + pad, inner.w - pad * 2.0, inner.h - pad * 2.0),
                    Color::new(0.2, 0.2, 0.2, 0.35),
                );
            }
        }

        // "one at a time" toggle, handy on touch screens
        let one = Rect::new(px + pw - cell * 3.2 - 6.0, py + 6.0, cell * 2.3, cell * 0.6);
        let label = if self.one_mode { "По одному: да" } else { "По одному: нет" };
        if ui::button(one, label, true) {
            self.one_mode = !self.one_mode;
        }
        if ui::button(close, "X", true) {
            self.close_screen();
            return;
        }

        // clicks
        let left = is_mouse_button_pressed(MouseButton::Left);
        let right = is_mouse_button_pressed(MouseButton::Right);
        if (left || right) && !ui::mouse_in(one) {
            if let Some(sr) = hovered {
                self.click_slot(sr, right || self.one_mode);
            } else if !ui::mouse_in(Rect::new(px, py, pw, ph)) {
                // dropping the held stack outside the window throws it
                if let Some(c) = self.cursor.take() {
                    if !self.mode.creative() {
                        let p = self.player.eye() + self.player.look_dir() * 0.8;
                        self.entities.spawn_drop(p, c);
                    }
                }
            }
        }

        // held stack follows the pointer
        let (mx, my) = ui::mouse();
        if let Some(c) = &self.cursor {
            let r = Rect::new(mx - cell * 0.5, my - cell * 0.5, cell, cell);
            ui::draw_stack(&self.atlas_tex, c, r);
            if self.touch.active {
                ui::tooltip(&c.item.name(), mx, my - cell * 0.4);
            }
        } else if let Some(sr) = hovered {
            if !self.touch.active {
                if let Some(st) = self.get_slot(sr) {
                    ui::tooltip(&st.item.name(), mx, my);
                }
            }
        }
    }
}

fn draw_crack(atlas: &Texture2D, p: Pos, tile_id: u16) {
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
            vertices.push(macroquad::models::Vertex::new2(pos, vec2(u0 + cu as f32 * s, v0 + (1 - cv) as f32 * s), WHITE));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    draw_mesh(&Mesh { vertices, indices, texture: Some(atlas.clone()) });
}

#[macroquad::main(window_conf)]
async fn main() {
    text::init();
    let mut game = Game::new();
    prevent_quit();
    // test hooks: KUBORIA_START=<mode 0..3> starts a new world, KUBORIA_SHOT=file.png saves a screenshot
    let shot = std::env::var("KUBORIA_SHOT").ok();
    if let Ok(m) = std::env::var("KUBORIA_START") {
        let mode = GameMode::from_u8(m.parse().unwrap_or(0));
        game.new_world(mode, Difficulty::Normal);
        game.screen = Screen::Playing;
    }
    // KUBORIA_TEST=mobs|inv|table|furnace: set up a scene for automated screenshots
    match std::env::var("KUBORIA_TEST").as_deref() {
        Ok("mobs") => {
            let p = game.player.pos;
            game.player.yaw = 0.0;
            game.player.pitch = -0.1;
            game.help_timer = 0.0;
            let kinds = [MobKind::Boar, MobKind::Ghoul, MobKind::Spider, MobKind::Slime, MobKind::Guardian];
            for (i, k) in kinds.iter().enumerate() {
                let z = (i as f32 - 2.0) * 2.6;
                let x = if *k == MobKind::Guardian { 12.0 } else { 6.0 };
                let mut m = entity::Mob::new(*k, p + vec3(x, 0.5, z));
                m.yaw = std::f32::consts::PI;
                game.entities.mobs.push(m);
            }
            for (i, it) in [Item::block(Block::Furnace), Item::tool(items::ToolKind::Sword, 2), Item::APPLE].iter().enumerate() {
                game.entities.spawn_drop(p + vec3(3.0, 1.0, i as f32 - 1.0), Stack::one(*it));
            }
            // clear a flat arena in front of the player
            let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            for x in px - 2..px + 18 {
                for z in pz - 9..pz + 10 {
                    for y in py..py + 10 {
                        game.world.set(x, y, z, Block::Air);
                    }
                    game.world.set(x, py - 1, z, Block::Grass);
                }
            }
        }
        Ok("back") => {
            game.travel();
            game.travel();
            game.help_timer = 0.0;
        }
        Ok("under") => {
            game.travel();
            game.help_timer = 0.0;
            game.player.pitch = -0.2;
        }
        Ok("torch") => {
            // a closed stone room lit only by a torch, lava and glowstone
            let p = game.player.pos;
            game.player.yaw = 0.0;
            game.player.pitch = -0.25;
            game.help_timer = 0.0;
            let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            for x in px - 3..=px + 10 {
                for z in pz - 6..=pz + 6 {
                    for y in py - 1..=py + 5 {
                        let wall = x == px - 3 || x == px + 10 || z == pz - 6 || z == pz + 6 || y == py - 1 || y == py + 5;
                        game.world.set(x, y, z, if wall { Block::Stone } else { Block::Air });
                    }
                }
            }
            game.world.set(px + 4, py, pz - 3, Block::Torch);
            for x in px + 6..=px + 8 {
                for z in pz + 1..=pz + 3 {
                    game.world.set(x, py - 1, z, Block::Lava);
                }
            }
            game.world.set(px + 9, py + 4, pz, Block::Glowstone);
            game.time_of_day = 0.6;
        }
        Ok("water") => {
            // a wall of leaves and glass close to the player with a pond behind it
            let p = game.player.pos;
            game.player.yaw = 0.0;
            game.player.pitch = -0.15;
            game.help_timer = 0.0;
            let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            for x in px - 2..px + 30 {
                for z in pz - 15..pz + 16 {
                    for y in py..py + 14 {
                        game.world.set(x, y, z, Block::Air);
                    }
                    let pond = x > px + 6;
                    game.world.set(x, py - 1, z, if pond { Block::Water } else { Block::Grass });
                    game.world.set(x, py - 2, z, Block::Sand);
                }
            }
            for z in pz - 4..pz + 5 {
                for y in py..py + 4 {
                    game.world.set(px + 3, y, z, if z < pz { Block::Leaves } else { Block::Glass });
                }
            }
        }
        Ok(t @ ("inv" | "table" | "furnace")) => {
            let sample = [
                Stack::new(Item::block(Block::Log), 12),
                Stack::new(Item::block(Block::Cobble), 40),
                Stack::one(Item::tool(items::ToolKind::Pickaxe, 1)),
                Stack::one(Item::tool(items::ToolKind::Sword, 3)),
                Stack::new(Item::COOKED_MEAT, 5),
                Stack::new(Item::COAL, 9),
                Stack::new(Item::IRON_INGOT, 3),
                Stack::new(Item::block(Block::Chest), 1),
                Stack::new(Item::GEM, 2),
            ];
            for (i, st) in sample.iter().enumerate() {
                game.inv.slots[i] = Some(*st);
                game.inv.slots[18 + i] = Some(*st);
            }
            game.player.health = 13.0;
            game.inv.armor = [
                Some(Stack::one(Item::armor(0, 1))),
                Some(Stack::one(Item::armor(1, 3))),
                None,
                Some(Stack::one(Item::armor(3, 0))),
            ];
            game.inv.slots[20] = Some(Stack::one(Item::armor(2, 2)));
            game.inv.slots[21] = Some(Stack::new(Item::block(Block::Torch), 16));
            game.player.hunger = 15.0;
            let planks = Some(Stack::new(Item::block(Block::Planks), 3));
            let stick = Some(Stack::new(Item::STICK, 2));
            let pos = (0, 200, 0);
            game.screen = match t {
                "inv" => {
                    game.craft_grid[0] = planks;
                    game.craft_grid[2] = planks;
                    Screen::Inventory
                }
                "table" => {
                    game.craft_grid = [planks, planks, planks, None, stick, None, None, stick, None];
                    Screen::Table(pos)
                }
                _ => {
                    let f = Furnace {
                        input: Some(Stack::new(Item::block(Block::IronOre), 4)),
                        fuel: Some(Stack::new(Item::COAL, 3)),
                        output: Some(Stack::new(Item::IRON_INGOT, 2)),
                        burn: 40.0,
                        burn_max: 80.0,
                        progress: 2.5,
                    };
                    game.world.block_entities.insert(pos, BlockEntity::Furnace(f));
                    Screen::Furnace(pos)
                }
            };
        }
        _ => {}
    }
    let mut frame = 0u32;
    if let Ok(pose) = std::env::var("KUBORIA_POSE") {
        // "dy,yaw,pitch,time"
        let v: Vec<f32> = pose.split(',').filter_map(|s| s.parse().ok()).collect();
        if v.len() == 4 {
            game.player.pos.y += v[0];
            game.player.flying = v[0] > 0.0;
            game.player.yaw = v[1];
            game.player.pitch = v[2];
            game.time_of_day = v[3];
            game.help_timer = 0.0;
        }
    }

    loop {
        frame += 1;
        let dt = get_frame_time().min(0.05);
        let (_, daylight, _, _) = game.sky();
        let in_menu = matches!(game.screen, Screen::Title | Screen::Worlds | Screen::NewWorld);
        let frozen = in_menu || game.screen == Screen::Paused;
        if !frozen || game.screen == Screen::Title {
            game.time_of_day = (game.time_of_day + dt / DAY_LENGTH).fract();
        }
        if in_menu {
            game.touch.update(false, false);
            game.player.yaw += dt * 0.05;
            game.player.pitch = -0.12;
        } else {
            game.handle_input(dt);
            if !frozen {
                game.survival_tick(dt);
                game.world_tick(dt, daylight);
            }
        }
        // keep the game smooth: shrink the view distance if frames drop for a while
        if !in_menu && get_time() > 20.0 && get_fps() < 24 {
            game.fps_low_timer += dt;
            if game.fps_low_timer > 5.0 && game.render_dist > 4 {
                game.render_dist -= 1;
                game.fps_low_timer = 0.0;
                game.msg(format!("Дальность уменьшена до {} для плавности", game.render_dist));
            }
        } else {
            game.fps_low_timer = (game.fps_low_timer - dt).max(0.0);
        }
        game.autosave_timer += dt;
        if game.autosave_timer > 60.0 && !in_menu && game.screen != Screen::Dead {
            game.save(false);
        }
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
            if !in_menu && game.screen != Screen::Dead {
                game.save(false);
            }
            break;
        }
        next_frame().await;
    }
}
