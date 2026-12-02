//! "A Última Chama" - the campaign built on top of the engine.
//!
//! Owns the state machine (title, story, play, pause, level clear, game over,
//! ending), the hero, enemies, the stone-block puzzle, the boss fight, the HUD and
//! the save file. Each frame: `update()` -> `sync_gpu()` -> `prepare()` -> `frame_data()`.

use crate::audio_events::{Music, Sfx};
use crate::camera::Camera;
use crate::input::Input;
use crate::levels::{self, Actor, Ambience, Level, Wisp, LEVEL_COUNT};
use crate::mesh::MeshBuilder;
use crate::particles::{Particle, ParticleSystem};
use crate::renderer::{FrameData, ParticleInstance, PointLight, PostSettings, Renderer, SpriteInstance};
use crate::sky::{sky_state, SkyState};
use crate::texture::{tiles::*, SpriteSheet};
use crate::ui::{self, Ui};
use crate::util::{smoothstep, Rng};
use glam::Vec3;
use std::collections::VecDeque;
use winit::keyboard::KeyCode;

#[path = "cutscene.rs"]
mod cutscene;
#[path = "reel.rs"]
pub mod reel;

const MAX_HP: i32 = 4;
const FLARE_CD: f32 = 2.6;
const FLARE_R: f32 = 4.6;

pub struct Settings {
    pub dof: bool,
    pub bloom: bool,
    pub shadows: bool,
    pub vignette: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Title { sel: usize, levels: bool },
    Story { page: usize },
    Playing,
    Paused { sel: usize },
    Clear,
    Dead,
    Ending,
}

#[derive(Clone, Copy, PartialEq)]
enum Next {
    Level(usize),
    Title,
    Story,
    Respawn,
    Ending,
    Diorama,
}

struct Hero {
    a: Actor,
    hp: i32,
    invuln: f32,
    knock: Vec3,
    flare_cd: f32,
    cast: f32,
    step_t: f32,
    /// 0..1 how high a beam of light has carried the hero (cutscenes)
    lift: f32,
    lift_dir: f32,
}

struct Dialog {
    lines: VecDeque<(String, String)>,
    shown: f32,
}

struct Boss {
    pos: Vec3,
    home: Vec3,
    hp: i32,
    t: f32,
    attack: f32,
    stagger: f32,
    hurt: f32,
    dying: f32,
    pattern: usize,
    /// 0 = still sealed under the dais, 1 = fully emerged
    rise: f32,
}

struct Orb {
    pos: Vec3,
    vel: Vec3,
    life: f32,
}

struct Pool {
    pos: Vec3,
    t: f32,
}

struct Beam {
    from: Vec3,
    to: Vec3,
    t: f32,
}

#[derive(Default, Clone)]
struct Save {
    unlocked: usize,
    embers: [usize; LEVEL_COUNT],
    finished: bool,
}

impl Save {
    fn path() -> std::path::PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local").join("share")))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        base.join("ultima_chama").join("save.txt")
    }
    fn load() -> Self {
        let mut s = Save { unlocked: 1, ..Default::default() };
        if cfg!(test) {
            return s;
        }
        if let Ok(txt) = std::fs::read_to_string(Self::path()) {
            for line in txt.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "unlocked" => s.unlocked = v.trim().parse().unwrap_or(1),
                        "finished" => s.finished = v.trim() == "1",
                        k if k.starts_with("embers") => {
                            if let Ok(i) = k[6..].parse::<usize>() {
                                if i < LEVEL_COUNT {
                                    s.embers[i] = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        s.unlocked = s.unlocked.clamp(1, LEVEL_COUNT);
        s
    }
    fn store(&self) {
        if cfg!(test) {
            return;
        }
        let p = Self::path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut txt = format!("unlocked={}\nfinished={}\n", self.unlocked, self.finished as u8);
        for (i, e) in self.embers.iter().enumerate() {
            txt += &format!("embers{i}={e}\n");
        }
        let _ = std::fs::write(p, txt);
    }
}

const STORY: &[&str] = &[
    "Há cem anos, o Devorador de Sóis engoliu o Sol e selou o céu num eclipse sem fim.",
    "Desde então, só a Chama Ancestral - guardada nos lampiões de Sunshade - mantém as sombras longe da vila.",
    "Esta noite, pela primeira vez, todos os lampiões se apagaram de uma só vez.",
    "Você é Lio, aprendiz de acendedor de lampiões. E a sua lanterna ainda queima.",
];

const ENDING: &[&str] = &[
    "Com o Devorador dissipado, o eclipse se desfez como fumaça ao vento.",
    "Pela primeira vez em cem anos, o Sol nasceu sobre Sunshade.",
    "Dizem que Lio nunca mais precisou acender um lampião. Mas, por via das dúvidas, a lanterna continua acesa.",
];

pub struct Game {
    sheet: SpriteSheet,
    level: Level,
    pub camera: Camera,
    render_cam: Camera,
    pub settings: Settings,
    screen: Screen,
    next: Option<Next>,
    fade: f32,
    time_of_day: f32,
    elapsed: f32,
    level_time: f32,
    deaths: u32,
    total_deaths: u32,
    total_time: f32,
    hero: Hero,
    particles: ParticleSystem,
    rng: Rng,
    dialog: Option<Dialog>,
    toast: Option<(String, f32)>,
    card: f32,
    flash: [f32; 4],
    shake: f32,
    checkpoint: Vec3,
    boss: Option<Boss>,
    orbs: Vec<Orb>,
    pools: Vec<Pool>,
    beams: Vec<Beam>,
    victory: f32,
    eclipse: f32,
    save: Save,
    world_dirty: bool,
    diorama: bool,
    pub quit: bool,
    push_t: f32,
    portal_open: bool,
    plates_pressed: usize,
    ending_t: f32,
    ui: Ui,
    out_sprites: Vec<SpriteInstance>,
    out_particles: Vec<ParticleInstance>,
    out_lights: Vec<PointLight>,
    dyn_mesh: MeshBuilder,
    pub sfx: Vec<Sfx>,
    pub music: Music,
    /// screenshot/testing: skip intro cards and dialogs
    pub skip_intro: bool,
    help: bool,
    minimap: bool,
    map_colors: Vec<[f32; 4]>,
    cutscene: Option<cutscene::Cutscene>,
    cam_tween: Option<cutscene::CamTween>,
    bars: f32,
    /// trailer recording: lower-third caption and end card
    caption: Option<String>,
    reel_endcard: bool,
    reel_opener: bool,
}

fn confirm(i: &Input) -> bool {
    i.was_pressed(KeyCode::Space) || i.was_pressed(KeyCode::Enter) || i.was_pressed(KeyCode::NumpadEnter)
}
fn up(i: &Input) -> bool {
    i.was_pressed(KeyCode::KeyW) || i.was_pressed(KeyCode::ArrowUp)
}
fn down(i: &Input) -> bool {
    i.was_pressed(KeyCode::KeyS) || i.was_pressed(KeyCode::ArrowDown)
}

impl Game {
    pub fn new(sheet: SpriteSheet) -> Self {
        let level = levels::build(0, &sheet);
        let hero = Hero { a: Actor::new("hero", level.spawn.x, level.spawn.z, level.spawn.y, 0.0), hp: MAX_HP, invuln: 0.0, knock: Vec3::ZERO, flare_cd: 0.0, cast: 0.0, step_t: 0.0, lift: 0.0, lift_dir: 0.0 };
        let mut g = Self {
            camera: Camera::new(16.0 / 9.0),
            render_cam: Camera::new(16.0 / 9.0),
            settings: Settings { dof: true, bloom: true, shadows: true, vignette: true },
            screen: Screen::Title { sel: 0, levels: false },
            next: None,
            fade: 1.0,
            time_of_day: 18.8,
            elapsed: 0.0,
            level_time: 0.0,
            deaths: 0,
            total_deaths: 0,
            total_time: 0.0,
            checkpoint: level.spawn,
            hero,
            particles: ParticleSystem::new(),
            rng: Rng::new(99),
            dialog: None,
            toast: None,
            card: 0.0,
            flash: [0.0; 4],
            shake: 0.0,
            boss: None,
            orbs: Vec::new(),
            pools: Vec::new(),
            beams: Vec::new(),
            victory: 0.0,
            eclipse: 0.0,
            save: Save::load(),
            world_dirty: true,
            diorama: false,
            quit: false,
            push_t: 0.0,
            portal_open: false,
            plates_pressed: 0,
            ending_t: 0.0,
            ui: Ui::new(),
            out_sprites: Vec::new(),
            out_particles: Vec::new(),
            out_lights: Vec::new(),
            dyn_mesh: MeshBuilder::default(),
            sfx: Vec::new(),
            music: Music::Title,
            skip_intro: false,
            help: false,
            minimap: true,
            map_colors: Vec::new(),
            cutscene: None,
            cam_tween: None,
            bars: 0.0,
            caption: None,
            reel_endcard: false,
            reel_opener: false,
            level,
            sheet,
        };
        g.enter_title();
        g
    }

    // ------------------------------------------------------------------ level management

    fn load_level(&mut self, id: usize) {
        self.level = levels::build(id, &self.sheet);
        self.world_dirty = true;
        self.diorama = false;
        let lv = &self.level;
        self.hero.a = Actor::new("hero", lv.spawn.x, lv.spawn.z, lv.spawn.y, 0.0);
        self.hero.a.face = -Vec3::Z;
        self.hero.hp = MAX_HP;
        self.hero.invuln = 0.0;
        self.hero.knock = Vec3::ZERO;
        self.hero.flare_cd = 0.0;
        self.checkpoint = lv.spawn;
        self.time_of_day = lv.time_start;
        self.level_time = 0.0;
        self.deaths = 0;
        self.particles.list.clear();
        self.orbs.clear();
        self.pools.clear();
        self.beams.clear();
        self.victory = 0.0;
        self.eclipse = lv.sky.eclipse;
        self.portal_open = false;
        self.plates_pressed = 0;
        let rise = if self.skip_intro { 1.0 } else { 0.0 };
        self.boss = lv.boss_home.map(|h| Boss { pos: h, home: h, hp: 4, t: 0.0, attack: 3.5, stagger: 0.0, hurt: 0.0, dying: 0.0, pattern: 0, rise });
        self.hero.lift = 0.0;
        self.hero.lift_dir = 0.0;
        self.cutscene = None;
        self.cam_tween = None;
        self.camera = Camera::new(self.camera.aspect);
        self.camera.distance = lv.cam_dist;
        self.camera.pitch = lv.cam_pitch;
        self.camera.target = lv.spawn + Vec3::Y;
        self.card = 0.0;
        self.dialog = None;
        self.music = match lv.ambience {
            Ambience::Town => Music::Town,
            Ambience::Forest => Music::Forest,
            Ambience::Desert => Music::Desert,
            Ambience::Summit => Music::Boss,
        };
        self.screen = Screen::Playing;
        self.build_map_colors();
    }

    /// Per-cell colours for the minimap, computed once per level.
    fn build_map_colors(&mut self) {
        use crate::world::Surface as S;
        let w = &self.level.world;
        let mut c = vec![[0.0f32; 4]; w.w * w.d];
        for z in 0..w.d {
            for x in 0..w.w {
                let i = w.idx(x, z);
                let h = w.height[i];
                let base: [f32; 3] = if h < 2 {
                    [0.16, 0.32, 0.58]
                } else if w.solid[i] {
                    if self.level.ambience == Ambience::Forest { [0.07, 0.2, 0.11] } else { [0.2, 0.17, 0.26] }
                } else {
                    match w.surface[i] {
                        S::Grass | S::Flowers => [0.33, 0.55, 0.25],
                        S::Forest => [0.26, 0.48, 0.24],
                        S::Sand => [0.86, 0.76, 0.5],
                        S::Path | S::Dirt => [0.74, 0.6, 0.4],
                        S::Cobble | S::Stone => [0.6, 0.6, 0.64],
                        S::Plank => [0.58, 0.4, 0.22],
                        S::SandFloor => [0.95, 0.85, 0.64],
                        S::DarkFloor => [0.32, 0.29, 0.42],
                        S::Rune => [0.68, 0.42, 0.98],
                        S::Plate => [1.0, 0.8, 0.3],
                    }
                };
                let k = (0.82 + (h - 2).max(0) as f32 * 0.09).min(1.3);
                c[i] = [base[0] * k, base[1] * k, base[2] * k, 1.0];
            }
        }
        // buildings, walls and other large obstacles
        for b in &w.blockers {
            if (b[2] - b[0]) * (b[3] - b[1]) < 0.6 {
                continue;
            }
            for z in b[1].floor() as i32..b[3].ceil() as i32 {
                for x in b[0].floor() as i32..b[2].ceil() as i32 {
                    let (cx, cz) = (x as f32 + 0.5, z as f32 + 0.5);
                    if w.in_bounds(x, z) && cx > b[0] && cx < b[2] && cz > b[1] && cz < b[3] {
                        c[w.idx(x as usize, z as usize)] = [0.5, 0.33, 0.27, 1.0];
                    }
                }
            }
        }
        self.map_colors = c;
    }

    fn enter_title(&mut self) {
        self.load_level(0);
        for l in &mut self.level.lamps {
            l.lit = true;
            l.lit_t = 10.0;
        }
        self.dialog = None;
        self.card = 0.0;
        self.time_of_day = 18.9;
        self.camera.distance = 46.0;
        self.camera.pitch = 30f32.to_radians();
        self.music = Music::Title;
        self.screen = Screen::Title { sel: 0, levels: false };
    }

    fn enter_diorama(&mut self) {
        self.load_level(0);
        self.diorama = true;
        self.dialog = None;
        self.card = 0.0;
        for l in &mut self.level.lamps {
            l.lit = true;
            l.lit_t = 10.0;
        }
        self.level.time_speed = 0.12;
    }

    fn go(&mut self, n: Next) {
        if self.next.is_none() {
            self.next = Some(n);
        }
    }

    fn apply_next(&mut self, n: Next) {
        match n {
            Next::Level(id) => {
                self.load_level(id);
                if !self.skip_intro {
                    let script = self.intro_script();
                    self.start_cutscene(script, true);
                }
            }
            Next::Title => self.enter_title(),
            Next::Story => {
                self.screen = Screen::Story { page: 0 };
            }
            Next::Diorama => self.enter_diorama(),
            Next::Respawn => self.respawn(),
            Next::Ending => {
                self.screen = Screen::Ending;
                self.ending_t = 0.0;
                self.music = Music::Dawn;
            }
        }
    }

    fn respawn(&mut self) {
        self.rebuild_dyn_blockers();
        let mut cp = self.checkpoint;
        if !self.level.world.can_stand(cp.x, cp.z, self.level.world.height_at(cp.x, cp.z), 0.3) {
            cp = self.level.world.free_spot_near(cp);
        }
        self.hero.a.pos = cp;
        self.hero.a.target = None;
        self.hero.hp = MAX_HP;
        self.hero.invuln = 1.5;
        self.hero.knock = Vec3::ZERO;
        self.camera.target = cp + Vec3::Y;
        self.level.wisps.retain(|w| !w.summoned);
        for w in &mut self.level.wisps {
            w.pos = w.home;
            w.target = w.home;
            w.dead = 0.0;
            w.stun = 0.0;
            w.chasing = false;
        }
        self.orbs.clear();
        self.pools.clear();
        if let Some(b) = &mut self.boss {
            b.hp = 4;
            b.attack = 3.5;
            b.stagger = 0.0;
            b.pos = b.home;
            for br in &mut self.level.braziers {
                br.lit = false;
                br.charge = 0.0;
            }
        }
        self.screen = Screen::Playing;
    }

    pub fn sky(&self) -> SkyState {
        let mut s = sky_state(self.time_of_day);
        let m = self.level.sky;
        // the summit mood fades out as the eclipse breaks
        let k = if self.level.sky.eclipse > 0.0 { self.eclipse } else { 1.0 };
        let mix = |v: Vec3| Vec3::ONE.lerp(v, k);
        s.sun_color *= mix(m.sun);
        s.sky_ambient *= mix(m.ambient);
        s.ground_ambient *= mix(m.ambient);
        s.horizon *= mix(m.horizon);
        s.zenith *= mix(m.horizon);
        s.fog_density = 0.0045 + (m.fog - 0.0045) * k;
        s.exposure *= 1.0 + (m.exposure - 1.0) * k;
        s
    }

    fn say(&mut self, speaker: &str, lines: &[&str]) {
        self.dialog = Some(Dialog { lines: lines.iter().map(|l| (speaker.to_string(), l.to_string())).collect(), shown: 0.0 });
    }

    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), 2.8));
    }

    // ------------------------------------------------------------------ update

    pub fn update(&mut self, dt: f32, input: &Input, aspect: f32) {
        let dt = dt.min(0.1);
        self.elapsed += dt;
        self.camera.aspect = aspect;
        self.flash[3] = (self.flash[3] - dt * 2.5).max(0.0);
        let want_bars = if self.cutscene.is_some() { 1.0 } else { 0.0 };
        self.bars += (want_bars - self.bars) * (1.0 - (-6.0 * dt).exp());
        self.shake = (self.shake - dt * 2.0).max(0.0);
        if let Some((_, t)) = &mut self.toast {
            *t -= dt;
            if *t <= 0.0 {
                self.toast = None;
            }
        }
        // fades between screens
        if let Some(n) = self.next {
            self.fade = (self.fade + dt * 2.2).min(1.0);
            if self.fade >= 1.0 {
                self.next = None;
                self.apply_next(n);
            }
        } else {
            self.fade = (self.fade - dt * 1.6).max(0.0);
        }
        for k in &input.pressed {
            match k {
                KeyCode::Digit1 => self.settings.dof = !self.settings.dof,
                KeyCode::Digit2 => self.settings.bloom = !self.settings.bloom,
                KeyCode::Digit3 => self.settings.shadows = !self.settings.shadows,
                KeyCode::Digit4 => self.settings.vignette = !self.settings.vignette,
                _ => {}
            }
        }

        // controls overlay: freezes the game while open
        if self.help {
            if input.was_pressed(KeyCode::KeyH) || input.was_pressed(KeyCode::Escape) || confirm(input) {
                self.help = false;
                self.sfx.push(Sfx::Select);
            }
            self.particles.update(dt, self.elapsed);
            return;
        }
        if input.was_pressed(KeyCode::KeyH) && matches!(self.screen, Screen::Title { .. } | Screen::Playing | Screen::Paused { .. }) && self.next.is_none() {
            self.help = true;
            self.sfx.push(Sfx::Confirm);
            return;
        }
        if input.was_pressed(KeyCode::KeyN) {
            self.minimap = !self.minimap;
        }
        match self.screen {
            Screen::Title { sel, levels } => self.update_title(dt, input, sel, levels),
            Screen::Story { page } => {
                self.time_of_day = 18.9;
                self.camera.yaw += dt * 0.05;
                if confirm(input) && self.next.is_none() {
                    self.sfx.push(Sfx::Confirm);
                    if page + 1 < STORY.len() {
                        self.screen = Screen::Story { page: page + 1 };
                    } else {
                        self.go(Next::Level(0));
                    }
                }
                if input.was_pressed(KeyCode::Escape) {
                    self.go(Next::Level(0));
                }
            }
            Screen::Playing => self.update_play(dt, input),
            Screen::Paused { sel } => self.update_pause(input, sel),
            Screen::Clear => {
                self.follow_camera(dt);
                if confirm(input) && self.next.is_none() {
                    self.sfx.push(Sfx::Confirm);
                    let id = self.level.id;
                    self.go(if id + 1 < LEVEL_COUNT { Next::Level(id + 1) } else { Next::Ending });
                }
            }
            Screen::Dead => {
                self.follow_camera(dt);
                if confirm(input) && self.next.is_none() {
                    self.go(Next::Respawn);
                }
            }
            Screen::Ending => {
                self.ending_t += dt;
                self.camera.yaw += dt * 0.06;
                self.time_of_day = (7.3 + self.ending_t * 0.03).min(10.0);
                if (confirm(input) || input.was_pressed(KeyCode::Escape)) && self.ending_t > 3.0 && self.next.is_none() {
                    self.go(Next::Title);
                }
            }
        }
        self.emit_ambient(dt);
        self.particles.update(dt, self.elapsed);
    }

    fn update_title(&mut self, dt: f32, input: &Input, sel: usize, levels: bool) {
        self.camera.yaw += dt * 0.06;
        self.camera.target = self.camera.target.lerp(Vec3::new(26.0, 3.0, 26.0), 1.0 - (-dt).exp());
        self.time_of_day = 18.9;
        if self.next.is_some() {
            return;
        }
        if levels {
            let n = self.save.unlocked;
            let mut s = sel;
            if up(input) {
                s = (s + n) % (n + 1);
                self.sfx.push(Sfx::Select);
            }
            if down(input) {
                s = (s + 1) % (n + 1);
                self.sfx.push(Sfx::Select);
            }
            self.screen = Screen::Title { sel: s, levels: true };
            if input.was_pressed(KeyCode::Escape) || (confirm(input) && s == n) {
                self.screen = Screen::Title { sel: 2, levels: false };
                self.sfx.push(Sfx::Confirm);
            } else if confirm(input) {
                self.sfx.push(Sfx::Confirm);
                self.go(Next::Level(s));
            }
            return;
        }
        let items = self.title_items();
        let mut s = sel.min(items.len() - 1);
        if up(input) {
            s = (s + items.len() - 1) % items.len();
            self.sfx.push(Sfx::Select);
        }
        if down(input) {
            s = (s + 1) % items.len();
            self.sfx.push(Sfx::Select);
        }
        self.screen = Screen::Title { sel: s, levels: false };
        if confirm(input) {
            self.sfx.push(Sfx::Confirm);
            match items[s].1 {
                0 => {
                    self.total_deaths = 0;
                    self.total_time = 0.0;
                    self.go(Next::Story)
                }
                1 => {
                    let lvl = (self.save.unlocked - 1).min(LEVEL_COUNT - 1);
                    self.go(Next::Level(lvl))
                }
                2 => self.screen = Screen::Title { sel: 0, levels: true },
                3 => self.go(Next::Diorama),
                _ => self.quit = true,
            }
        }
        if input.was_pressed(KeyCode::Escape) {
            self.quit = true;
        }
    }

    fn title_items(&self) -> Vec<(&'static str, usize)> {
        let mut v = vec![("Novo jogo", 0)];
        if self.save.unlocked > 1 {
            v.push(("Continuar", 1));
            v.push(("Escolher fase", 2));
        }
        v.push(("Modo diorama", 3));
        v.push(("Sair", 4));
        v
    }

    fn pause_items(&self) -> Vec<String> {
        let on = |b: bool| if b { "ligado" } else { "desligado" };
        vec![
            "Continuar".into(),
            "Controles (H)".into(),
            "Recomeçar fase".into(),
            format!("Profundidade de campo: {}", on(self.settings.dof)),
            format!("Brilho (bloom): {}", on(self.settings.bloom)),
            format!("Sombras: {}", on(self.settings.shadows)),
            "Voltar ao título".into(),
            "Sair do jogo".into(),
        ]
    }

    fn update_pause(&mut self, input: &Input, sel: usize) {
        let n = self.pause_items().len();
        let mut s = sel;
        if up(input) {
            s = (s + n - 1) % n;
            self.sfx.push(Sfx::Select);
        }
        if down(input) {
            s = (s + 1) % n;
            self.sfx.push(Sfx::Select);
        }
        self.screen = Screen::Paused { sel: s };
        if input.was_pressed(KeyCode::Escape) || input.was_pressed(KeyCode::KeyP) {
            self.screen = Screen::Playing;
            return;
        }
        if confirm(input) {
            self.sfx.push(Sfx::Confirm);
            match s {
                0 => self.screen = Screen::Playing,
                1 => self.help = true,
                2 => {
                    let id = self.level.id;
                    self.go(if self.diorama { Next::Diorama } else { Next::Level(id) });
                }
                3 => self.settings.dof = !self.settings.dof,
                4 => self.settings.bloom = !self.settings.bloom,
                5 => self.settings.shadows = !self.settings.shadows,
                6 => self.go(Next::Title),
                _ => self.quit = true,
            }
        }
    }

    fn camera_controls(&mut self, dt: f32, input: &Input) {
        let cam = &mut self.camera;
        if input.is_down(KeyCode::KeyQ) {
            cam.yaw -= 1.4 * dt;
        }
        if input.is_down(KeyCode::KeyE) {
            cam.yaw += 1.4 * dt;
        }
        if input.is_down(KeyCode::PageUp) || input.is_down(KeyCode::KeyR) {
            cam.pitch = (cam.pitch + 0.8 * dt).min(1.2);
        }
        if input.is_down(KeyCode::PageDown) || input.is_down(KeyCode::KeyG) {
            cam.pitch = (cam.pitch - 0.8 * dt).max(0.2);
        }
        if input.is_down(KeyCode::Equal) || input.is_down(KeyCode::NumpadAdd) {
            cam.distance = (cam.distance - 20.0 * dt).max(16.0);
        }
        if input.is_down(KeyCode::Minus) || input.is_down(KeyCode::NumpadSubtract) {
            cam.distance = (cam.distance + 20.0 * dt).min(70.0);
        }
        cam.yaw -= input.drag.0 * 0.005;
        cam.pitch = (cam.pitch + input.drag.1 * 0.004).clamp(0.2, 1.2);
        if input.scroll != 0.0 {
            cam.distance = (cam.distance * (1.0 - input.scroll * 0.08)).clamp(16.0, 70.0);
        }
    }

    fn follow_camera(&mut self, dt: f32) {
        let h = self.hero.a.pos;
        let mut want = Vec3::new(h.x, h.y + 1.0, h.z);
        if let Some(b) = &self.boss {
            if b.dying < 1.0 {
                want = want.lerp(b.pos, 0.22);
            }
        }
        let k = 1.0 - (-5.0 * dt).exp();
        self.camera.target = self.camera.target.lerp(want, k);
    }

    fn update_play(&mut self, dt: f32, input: &Input) {
        self.card = (self.card - dt).max(0.0);
        self.time_of_day = (self.time_of_day + dt * self.level.time_speed).rem_euclid(24.0);
        if self.diorama {
            for k in &input.pressed {
                match k {
                    KeyCode::BracketLeft => self.time_of_day = (self.time_of_day - 0.5).rem_euclid(24.0),
                    KeyCode::BracketRight => self.time_of_day = (self.time_of_day + 0.5).rem_euclid(24.0),
                    KeyCode::KeyT => self.level.time_speed = if self.level.time_speed > 0.0 { 0.0 } else { 0.12 },
                    KeyCode::Digit5 => self.level.time_speed = if self.level.time_speed > 0.5 { 0.12 } else { 1.5 },
                    _ => {}
                }
            }
        }
        self.update_npcs(dt);
        self.tick_background(dt);
        if self.cutscene.is_some() {
            self.update_cutscene(dt, input);
            return;
        }
        self.camera_controls(dt, input);

        // dialogue freezes the action
        if self.dialog.is_some() {
            self.tick_dialog(dt, input);
            self.hero.a.moving = false;
            self.follow_camera(dt);
            return;
        }
        if input.was_pressed(KeyCode::Escape) || input.was_pressed(KeyCode::KeyP) {
            self.screen = Screen::Paused { sel: 0 };
            self.sfx.push(Sfx::Select);
            return;
        }
        if self.next.is_some() {
            self.follow_camera(dt);
            return;
        }
        self.level_time += dt;
        self.total_time += dt;

        self.rebuild_dyn_blockers();
        self.move_hero(dt, input);
        self.interact(dt, input);
        self.pickups();
        self.update_wisps(dt);
        self.update_puzzle(dt, input);
        self.update_boss(dt);
        self.animate_world(dt);
        self.update_objectives(dt);
        if self.cam_tween.is_none() {
            self.follow_camera(dt);
        }
    }

    /// World animations that also run during cutscenes (thorns, gate, sliding blocks).
    fn animate_world(&mut self, dt: f32) {
        let seeds_done = !self.level.seeds.is_empty() && self.level.seeds.iter().all(|s| s.taken);
        if let Some(t) = &mut self.level.thorns {
            if seeds_done && t.open < 1.0 {
                if t.open == 0.0 {
                    self.sfx.push(Sfx::Thorns);
                }
                t.open = (t.open + dt / 2.0).min(1.0);
            }
        }
        for b in &mut self.level.blocks {
            b.t = (b.t + dt / 0.28).min(1.0);
        }
        if let Some(g) = &mut self.level.gate {
            if g.open && g.sink < 1.0 {
                g.sink = (g.sink + dt / 2.6).min(1.0);
            }
        }
        if let Some(g) = &self.level.gate {
            if g.open && g.sink < 1.0 && self.rng.chance(dt * 30.0) {
                let c = g.cells[(self.rng.next_u32() as usize) % g.cells.len()];
                self.dust_burst(Vec3::new(c.0 as f32 + 0.5, 2.1, c.1 as f32 + 0.5), 3, [0.85, 0.72, 0.5]);
            }
        }
    }

    fn update_npcs(&mut self, dt: f32) {
        let hero_pos = self.hero.a.pos;
        for i in 0..self.level.npcs.len() {
            let a = &mut self.level.npcs[i].actor;
            if a.dancer {
                a.anim += dt;
                continue;
            }
            // NPCs stop and look at the hero when close
            if (a.pos - hero_pos).length() < 2.2 {
                a.moving = false;
                a.face = (hero_pos - a.pos).normalize_or_zero();
                continue;
            }
            if a.radius <= 0.0 {
                continue;
            }
            let pos = a.pos;
            let mut dir = Vec3::ZERO;
            if a.wait > 0.0 {
                a.wait -= dt;
            } else if let Some(t) = a.target {
                let d = t - pos;
                if d.length() < 0.15 {
                    a.target = None;
                    a.wait = self.rng.range(1.0, 4.0);
                } else {
                    dir = Vec3::new(d.x, 0.0, d.z).normalize();
                }
            } else {
                let t = a.home + Vec3::new(self.rng.range(-a.radius, a.radius), 0.0, self.rng.range(-a.radius, a.radius));
                if self.level.world.can_stand(t.x, t.z, self.level.world.height_at(pos.x, pos.z), 0.3) {
                    a.target = Some(t);
                } else {
                    a.wait = 0.2;
                }
            }
            let before = a.pos;
            move_actor(&self.level.world, a, dir, 1.7, dt);
            if dir != Vec3::ZERO && (a.pos - before).length() < 0.2 * dt {
                a.target = None;
                a.wait = 0.3;
            }
        }
    }

    fn rebuild_dyn_blockers(&mut self) {
        let lv = &mut self.level;
        lv.world.dyn_blockers.clear();
        for b in &lv.blocks {
            let (x, z) = (b.cell.0 as f32, b.cell.1 as f32);
            lv.world.dyn_blockers.push([x + 0.02, z + 0.02, x + 0.98, z + 0.98]);
        }
        if let Some(g) = &lv.gate {
            if g.sink < 0.75 {
                for &(x, z) in &g.cells {
                    lv.world.dyn_blockers.push([x as f32, z as f32, x as f32 + 1.0, z as f32 + 1.0]);
                }
            }
        }
        if let Some(t) = &lv.thorns {
            if t.open < 0.5 {
                lv.world.dyn_blockers.push(t.blocker);
            }
        }
    }

    fn move_hero(&mut self, dt: f32, input: &Input) {
        self.hero.invuln = (self.hero.invuln - dt).max(0.0);
        self.hero.flare_cd = (self.hero.flare_cd - dt).max(0.0);
        self.hero.cast = (self.hero.cast - dt).max(0.0);
        let fwd = self.camera.forward_xz();
        let right = self.camera.right_xz();
        let mut mv = Vec3::ZERO;
        if input.is_down(KeyCode::KeyW) || input.is_down(KeyCode::ArrowUp) {
            mv += fwd;
        }
        if input.is_down(KeyCode::KeyS) || input.is_down(KeyCode::ArrowDown) {
            mv -= fwd;
        }
        if input.is_down(KeyCode::KeyD) || input.is_down(KeyCode::ArrowRight) {
            mv += right;
        }
        if input.is_down(KeyCode::KeyA) || input.is_down(KeyCode::ArrowLeft) {
            mv -= right;
        }
        let run = input.is_down(KeyCode::ShiftLeft) || input.is_down(KeyCode::ShiftRight);
        let speed = if run { 6.8 } else { 4.2 };
        let world = &self.level.world;
        // knockback
        if self.hero.knock.length_squared() > 0.01 {
            let k = self.hero.knock * dt;
            let a = &mut self.hero.a;
            let cur = world.height_at(a.pos.x, a.pos.z);
            if world.can_stand(a.pos.x + k.x, a.pos.z, cur, 0.3) {
                a.pos.x += k.x;
            }
            if world.can_stand(a.pos.x, a.pos.z + k.z, cur, 0.3) {
                a.pos.z += k.z;
            }
            self.hero.knock *= (1.0 - 8.0 * dt).max(0.0);
        }
        move_actor(world, &mut self.hero.a, mv.normalize_or_zero(), speed, dt);
        if self.hero.a.moving {
            self.hero.step_t += dt * if run { 1.7 } else { 1.0 };
            if self.hero.step_t > 0.32 {
                self.hero.step_t = 0.0;
                self.sfx.push(Sfx::Step);
            }
            if self.rng.chance(dt * if run { 18.0 } else { 9.0 }) {
                let p = self.hero.a.pos;
                let col = if self.level.ambience == Ambience::Summit { [0.4, 0.35, 0.5, 0.45] } else { [0.85, 0.75, 0.55, 0.45] };
                self.particles.spawn(Particle {
                    pos: p + Vec3::new(0.0, 0.08, 0.0), vel: Vec3::new(self.rng.range(-0.3, 0.3), 0.4, self.rng.range(-0.3, 0.3)), life: 0.6, max_life: 0.6,
                    size0: 0.2, size1: 0.5, color0: col, color1: [col[0], col[1], col[2], 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 2.0, gravity: 0.0, sway: 0.0,
                });
            }
        }
        // pushing blocks: walking into a block along an axis for a moment
        let mut pushing = false;
        if self.hero.a.moving && !self.level.blocks.is_empty() {
            let d = mv.normalize_or_zero();
            let (ax, az) = if d.x.abs() > d.z.abs() * 1.4 { (d.x.signum() as i32, 0) } else if d.z.abs() > d.x.abs() * 1.4 { (0, d.z.signum() as i32) } else { (0, 0) };
            if ax != 0 || az != 0 {
                let p = self.hero.a.pos + Vec3::new(ax as f32 * 0.6, 0.0, az as f32 * 0.6);
                let cell = (p.x.floor() as i32, p.z.floor() as i32);
                if let Some(bi) = self.level.blocks.iter().position(|b| b.cell == cell && b.t >= 1.0) {
                    pushing = true;
                    self.push_t += dt;
                    if self.push_t > 0.22 {
                        self.push_t = 0.0;
                        let dest = (cell.0 + ax, cell.1 + az);
                        if self.block_cell_free(dest) {
                            let b = &mut self.level.blocks[bi];
                            b.from = (b.cell.0 as f32, b.cell.1 as f32);
                            b.cell = dest;
                            b.t = 0.0;
                            self.sfx.push(Sfx::Push);
                            self.shake = self.shake.max(0.15);
                            self.dust_burst(Vec3::new(cell.0 as f32 + 0.5, 2.05, cell.1 as f32 + 0.5), 10, [0.9, 0.78, 0.55]);
                        }
                    }
                }
            }
        }
        if !pushing {
            self.push_t = 0.0;
        }
        // flare
        if input.was_pressed(KeyCode::KeyF) && self.hero.flare_cd <= 0.0 {
            self.flare();
        }
    }

    fn block_cell_free(&self, c: (i32, i32)) -> bool {
        let w = &self.level.world;
        if !w.in_bounds(c.0, c.1) || w.h(c.0, c.1) != Some(2) || w.solid[w.idx(c.0 as usize, c.1 as usize)] {
            return false;
        }
        if self.level.blocks.iter().any(|b| b.cell == c) {
            return false;
        }
        let (cx, cz) = (c.0 as f32 + 0.5, c.1 as f32 + 0.5);
        if w.blockers.iter().any(|b| cx > b[0] - 0.4 && cx < b[2] + 0.4 && cz > b[1] - 0.4 && cz < b[3] + 0.4) {
            return false;
        }
        if let Some(g) = &self.level.gate {
            if g.cells.contains(&c) {
                return false;
            }
        }
        let h = self.hero.a.pos;
        !(h.x > c.0 as f32 - 0.2 && h.x < c.0 as f32 + 1.2 && h.z > c.1 as f32 - 0.2 && h.z < c.1 as f32 + 1.2)
    }

    fn flare(&mut self) {
        self.hero.flare_cd = FLARE_CD;
        self.hero.cast = 0.45;
        self.sfx.push(Sfx::Flare);
        self.flash = [1.0, 0.9, 0.6, 0.22];
        let c = self.hero.a.pos + Vec3::Y * 1.0;
        for i in 0..48 {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            let v = Vec3::new(a.cos(), self.rng.range(-0.1, 0.4), a.sin()) * self.rng.range(5.0, 8.0);
            self.particles.spawn(Particle {
                pos: c, vel: v, life: 0.55, max_life: 0.55, size0: 0.35, size1: 0.1, color0: [1.0, 0.85, 0.45, 1.0], color1: [1.0, 0.5, 0.15, 0.0],
                square: true, additive: 1.0, intensity: 5.0, drag: 3.0, gravity: 0.0, sway: 0.0,
            });
        }
        let hp = self.hero.a.pos;
        let mut killed = 0;
        for w in &mut self.level.wisps {
            if w.dead <= 0.0 && (w.pos - hp).length() < FLARE_R {
                w.dead = 14.0;
                killed += 1;
                let p = w.pos;
                for _ in 0..24 {
                    let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.0, 1.5), self.rng.range(-1.0, 1.0)) * 2.5;
                    self.particles.spawn(Particle {
                        pos: p + Vec3::Y * 0.6, vel: v, life: 0.9, max_life: 0.9, size0: 0.5, size1: 0.05, color0: [0.35, 0.2, 0.6, 0.9], color1: [0.9, 0.7, 1.0, 0.0],
                        square: true, additive: 0.6, intensity: 2.0, drag: 2.0, gravity: -0.5, sway: 0.0,
                    });
                }
            }
        }
        if killed > 0 {
            self.level.wisps.retain(|w| !(w.summoned && w.dead > 0.0));
        }
        self.orbs.retain(|o| (o.pos - hp).length() > FLARE_R);
    }

    fn interact(&mut self, dt: f32, input: &Input) {
        let hp = self.hero.a.pos;
        let pressed = confirm(input);
        let held = input.is_down(KeyCode::Space) || input.is_down(KeyCode::Enter);
        // braziers: hold to ignite
        let mut lit_now = None;
        for (i, b) in self.level.braziers.iter_mut().enumerate() {
            if b.lit {
                continue;
            }
            let near = (b.pos - hp).length() < 2.0;
            if near && held {
                b.charge += dt / 1.1;
                if self.rng.chance(dt * 30.0) {
                    let p = b.pos + Vec3::new(self.rng.range(-0.4, 0.4), 1.4, self.rng.range(-0.2, 0.2));
                    self.particles.spawn(Particle {
                        pos: p, vel: Vec3::new(0.0, 1.5, 0.0), life: 0.5, max_life: 0.5, size0: 0.2, size1: 0.05, color0: [1.0, 0.7, 0.3, 1.0], color1: [1.0, 0.3, 0.1, 0.0],
                        square: true, additive: 1.0, intensity: 4.0, drag: 0.5, gravity: 0.0, sway: 0.3,
                    });
                }
                if b.charge >= 1.0 {
                    b.lit = true;
                    lit_now = Some(i);
                }
            } else {
                b.charge = (b.charge - dt * 0.8).max(0.0);
            }
        }
        if let Some(i) = lit_now {
            self.ignite_brazier(i);
        }
        if !pressed {
            return;
        }
        match self.nearest_interactable() {
            Some(Interact::Npc(i)) => {
                let done = self.portal_open;
                let n = &self.level.npcs[i];
                let lines: Vec<&str> = if done && !n.after.is_empty() { n.after.clone() } else { n.lines.clone() };
                let name = n.name;
                self.say(name, &lines);
                self.sfx.push(Sfx::Confirm);
            }
            Some(Interact::Lamp(i)) => {
                let l = &mut self.level.lamps[i];
                l.lit = true;
                l.lit_t = 0.0;
                let p = l.pos;
                let cp = l.checkpoint;
                self.sfx.push(Sfx::Light);
                self.flash = [1.0, 0.8, 0.5, 0.12];
                for _ in 0..30 {
                    let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.5, 2.5), self.rng.range(-1.0, 1.0)) * 1.5;
                    self.particles.spawn(Particle {
                        pos: p + Vec3::Y * 2.5, vel: v, life: 1.0, max_life: 1.0, size0: 0.16, size1: 0.04, color0: [1.0, 0.85, 0.4, 1.0], color1: [1.0, 0.4, 0.1, 0.0],
                        square: true, additive: 1.0, intensity: 5.0, drag: 1.2, gravity: 1.5, sway: 0.2,
                    });
                }
                if cp {
                    self.checkpoint = self.level.world.free_spot_near(p);
                    self.hero.hp = MAX_HP;
                    self.toast("Lampião aceso! Progresso salvo e vida restaurada.");
                } else {
                    let (lit, total) = self.lamp_count();
                    self.toast(format!("Lampião aceso! {lit}/{total}"));
                }
            }
            Some(Interact::Sign(i)) => {
                let t = self.level.signs[i].text;
                self.say("Placa", &[t]);
                self.sfx.push(Sfx::Confirm);
            }
            None => {}
        }
    }

    fn ignite_brazier(&mut self, i: usize) {
        let p = self.level.braziers[i].pos;
        self.sfx.push(Sfx::Light);
        self.flash = [1.0, 0.75, 0.4, 0.35];
        self.shake = 0.6;
        for _ in 0..60 {
            let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.5, 3.0), self.rng.range(-1.0, 1.0)) * 2.0;
            self.particles.spawn(Particle {
                pos: p + Vec3::Y * 1.5, vel: v, life: 1.2, max_life: 1.2, size0: 0.25, size1: 0.05, color0: [1.0, 0.85, 0.4, 1.0], color1: [1.0, 0.3, 0.1, 0.0],
                square: true, additive: 1.0, intensity: 6.0, drag: 1.0, gravity: 1.0, sway: 0.2,
            });
        }
        if let Some(b) = &mut self.boss {
            self.beams.push(Beam { from: p + Vec3::Y * 1.6, to: b.pos + Vec3::Y * 3.2, t: 0.0 });
            b.hp -= 1;
            b.stagger = 1.6;
            b.hurt = 0.5;
            b.attack = b.attack.max(2.2);
            self.sfx.push(Sfx::BossHit);
            if b.hp <= 0 {
                b.dying = 0.0001;
                self.sfx.push(Sfx::BossRoar);
                self.orbs.clear();
                self.pools.clear();
                self.level.wisps.clear();
                let sc = self.victory_script();
                self.start_cutscene(sc, false);
            } else {
                let left = b.hp;
                self.toast(format!("O Devorador cambaleia! Braseiros restantes: {left}"));
            }
        }
    }

    fn lamp_count(&self) -> (usize, usize) {
        let goal: Vec<_> = self.level.lamps.iter().filter(|l| l.goal).collect();
        (goal.iter().filter(|l| l.lit).count(), goal.len())
    }

    fn nearest_interactable(&self) -> Option<Interact> {
        let hp = self.hero.a.pos;
        let mut best: Option<(f32, Interact)> = None;
        let mut consider = |d: f32, max: f32, it: Interact| {
            if d < max && best.as_ref().map_or(true, |b| d < b.0) {
                best = Some((d, it));
            }
        };
        let flat = |a: Vec3, b: Vec3| ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt() + (a.y - b.y).abs() * 0.5;
        for (i, n) in self.level.npcs.iter().enumerate() {
            consider(flat(n.actor.pos, hp), 1.9, Interact::Npc(i));
        }
        for (i, l) in self.level.lamps.iter().enumerate() {
            if !l.lit {
                consider(flat(l.pos, hp), 1.7, Interact::Lamp(i));
            }
        }
        for (i, s) in self.level.signs.iter().enumerate() {
            consider(flat(s.pos, hp), 1.5, Interact::Sign(i));
        }
        best.map(|b| b.1)
    }

    fn pickups(&mut self) {
        let hp = self.hero.a.pos;
        let mut got_ember = None;
        for e in &mut self.level.embers {
            if !e.taken && ((e.pos.x - hp.x).powi(2) + (e.pos.z - hp.z).powi(2)).sqrt() < 0.8 && (e.pos.y - hp.y).abs() < 1.5 {
                e.taken = true;
                got_ember = Some(e.pos);
            }
        }
        if let Some(p) = got_ember {
            self.sfx.push(Sfx::Ember);
            self.burst(p + Vec3::Y * 0.8, 20, [1.0, 0.6, 0.2]);
            let n = self.level.embers.iter().filter(|e| e.taken).count();
            let t = self.level.embers.len();
            self.toast(format!("Brasa da Chama encontrada! {n}/{t}"));
        }
        let mut got_seed = None;
        for s in &mut self.level.seeds {
            if !s.taken && ((s.pos.x - hp.x).powi(2) + (s.pos.z - hp.z).powi(2)).sqrt() < 1.25 {
                s.taken = true;
                got_seed = Some(s.pos);
            }
        }
        if let Some(p) = got_seed {
            self.sfx.push(Sfx::Seed);
            self.flash = [1.0, 0.95, 0.7, 0.3];
            self.burst(p + Vec3::Y * 0.5, 40, [1.0, 0.9, 0.5]);
            let n = self.level.seeds.iter().filter(|s| s.taken).count();
            let t = self.level.seeds.len();
            self.hero.hp = MAX_HP;
            if n == t {
                self.toast("As três sementes brilham! Os espinhos do santuário recuam...");
                let sc = self.thorns_script();
                self.start_cutscene(sc, false);
            } else {
                self.toast(format!("Semente de Luz recuperada! {n}/{t}"));
            }
        }
    }

    fn hurt(&mut self, from: Vec3) {
        if self.hero.invuln > 0.0 || self.victory > 0.0 {
            return;
        }
        self.hero.hp -= 1;
        self.hero.invuln = 1.4;
        let d = Vec3::new(self.hero.a.pos.x - from.x, 0.0, self.hero.a.pos.z - from.z).normalize_or_zero();
        self.hero.knock = d * 9.0;
        self.flash = [0.9, 0.05, 0.1, 0.45];
        self.shake = 0.5;
        self.sfx.push(Sfx::Hurt);
        if self.hero.hp <= 0 {
            self.deaths += 1;
            self.total_deaths += 1;
            self.screen = Screen::Dead;
            self.sfx.push(Sfx::Death);
        }
    }

    fn update_wisps(&mut self, dt: f32) {
        let hp = self.hero.a.pos;
        let safe: Vec<Vec3> = self.level.lamps.iter().filter(|l| l.lit && l.checkpoint).map(|l| l.pos).collect();
        let in_safe = safe.iter().any(|s| ((s.x - hp.x).powi(2) + (s.z - hp.z).powi(2)).sqrt() < 3.4);
        let boss_level = self.boss.is_some();
        let mut hit: Option<Vec3> = None;
        let world = &self.level.world;
        for w in &mut self.level.wisps {
            w.phase += dt;
            if w.dead > 0.0 {
                w.dead -= dt;
                if w.dead <= 0.0 && (w.home - hp).length() < 7.0 {
                    w.dead = 2.0; // don't pop back in right on top of the player
                } else if w.dead <= 0.0 {
                    w.pos = w.home;
                    w.target = w.home;
                }
                continue;
            }
            if w.stun > 0.0 {
                w.stun -= dt;
                continue;
            }
            let to_hero = Vec3::new(hp.x - w.pos.x, 0.0, hp.z - w.pos.z);
            let dist = to_hero.length();
            let leash = (w.pos - w.home).length();
            let aggro = if boss_level || w.summoned { 30.0 } else { 6.5 };
            w.chasing = dist < aggro && !in_safe && leash < w.roam * 3.0 + 4.0 && (w.chasing || dist < aggro * 0.8);
            let (dir, speed) = if w.chasing {
                (to_hero / dist.max(0.01), if boss_level { 3.1 } else { 2.75 })
            } else {
                if (w.target - w.pos).length() < 0.3 {
                    let r = w.roam;
                    let a = (w.phase * 12.9898).sin() * 43758.5453;
                    let (ox, oz) = (a.fract() * 2.0 - 1.0, (a * 1.37).fract() * 2.0 - 1.0);
                    w.target = w.home + Vec3::new(ox * r, 0.0, oz * r);
                }
                let d = w.target - w.pos;
                (Vec3::new(d.x, 0.0, d.z).normalize_or_zero(), 1.2)
            };
            let mut np = w.pos + dir * speed * dt;
            for s in &safe {
                let d = Vec3::new(np.x - s.x, 0.0, np.z - s.z);
                if d.length() < 3.2 {
                    np = Vec3::new(s.x, np.y, s.z) + d.normalize_or_zero() * 3.2;
                }
            }
            let g = world.height_at(np.x, np.z).max(2.0);
            np.y = g + 0.35 + (w.phase * 2.3).sin() * 0.12;
            w.pos = np;
            if dist < 0.65 && hit.is_none() {
                hit = Some(w.pos);
                w.stun = 1.2;
                w.chasing = false;
                w.pos -= to_hero.normalize_or_zero() * 1.2;
            }
        }
        if let Some(p) = hit {
            self.hurt(p);
        }
    }

    fn update_puzzle(&mut self, _dt: f32, input: &Input) {
        if self.level.blocks.is_empty() {
            return;
        }
        let gate_open = self.level.gate.as_ref().map_or(false, |g| g.open);
        if input.was_pressed(KeyCode::KeyX) && !gate_open {
            let hero = self.hero.a.pos;
            let mut ok = true;
            for b in &self.level.blocks {
                let (x, z) = (b.start.0 as f32, b.start.1 as f32);
                if hero.x > x - 0.4 && hero.x < x + 1.4 && hero.z > z - 0.4 && hero.z < z + 1.4 {
                    ok = false;
                }
            }
            if ok {
                for i in 0..self.level.blocks.len() {
                    let c = self.level.blocks[i].cell;
                    self.dust_burst(Vec3::new(c.0 as f32 + 0.5, 2.3, c.1 as f32 + 0.5), 14, [0.9, 0.8, 0.6]);
                    let b = &mut self.level.blocks[i];
                    b.cell = b.start;
                    b.from = (b.start.0 as f32, b.start.1 as f32);
                    b.t = 1.0;
                }
                self.sfx.push(Sfx::Gate);
                self.toast("Os blocos voltaram ao lugar.");
            } else {
                self.toast("Saia de perto da posição inicial dos blocos.");
            }
        }
        let pressed = self.level.plates.iter().filter(|p| self.level.blocks.iter().any(|b| b.cell == **p && b.t >= 1.0)).count();
        if pressed > self.plates_pressed {
            self.sfx.push(Sfx::Plate);
            self.flash = [1.0, 0.85, 0.4, 0.15];
            let total = self.level.plates.len();
            if pressed < total {
                self.toast(format!("Placa do sol ativada! {pressed}/{total}"));
            }
        }
        self.plates_pressed = pressed;
        let all = pressed == self.level.plates.len();
        let mut opened_now = false;
        if let Some(g) = &mut self.level.gate {
            if all && !g.open {
                g.open = true;
                opened_now = true;
            }
        }
        if opened_now {
            self.sfx.push(Sfx::Gate);
            self.shake = 1.2;
            self.toast("O portão do templo se abre!");
            self.flash = [1.0, 0.85, 0.4, 0.3];
            let sc = self.gate_script();
            self.start_cutscene(sc, false);
        }
    }

    fn update_boss(&mut self, dt: f32) {
        let Some(b) = &mut self.boss else { return };
        let hp_pos = self.hero.a.pos;
        b.t += dt;
        b.hurt = (b.hurt - dt).max(0.0);
        for beam in &mut self.beams {
            beam.t += dt;
        }
        self.beams.retain(|bm| bm.t < 1.2);
        if b.dying > 0.0 {
            b.dying += dt / 3.5;
            self.shake = self.shake.max(0.4);
            if self.rng.chance(dt * 40.0) {
                let p = b.pos + Vec3::new(self.rng.range(-2.0, 2.0), self.rng.range(0.5, 6.0), self.rng.range(-1.0, 1.0));
                let v = Vec3::new(self.rng.range(-2.0, 2.0), self.rng.range(1.0, 4.0), self.rng.range(-2.0, 2.0));
                self.particles.spawn(Particle {
                    pos: p, vel: v, life: 1.4, max_life: 1.4, size0: 0.6, size1: 0.05, color0: [0.4, 0.2, 0.7, 1.0], color1: [1.0, 0.9, 0.6, 0.0],
                    square: true, additive: 0.7, intensity: 3.0, drag: 1.0, gravity: -0.5, sway: 0.3,
                });
            }
            if b.dying >= 1.0 && self.victory == 0.0 {
                self.victory = 0.0001;
                self.flash = [1.0, 0.95, 0.85, 1.0];
                self.sfx.push(Sfx::Victory);
                self.music = Music::Dawn;
            }
            if self.victory > 0.0 {
                self.victory += dt;
                self.eclipse = (1.0 - self.victory / 5.0).max(0.0);
                self.time_of_day = 0.6 + smoothstep(0.0, 8.0, self.victory) * 6.4;
                if self.victory > 9.5 && self.next.is_none() {
                    self.level_cleared();
                    self.go(Next::Ending);
                }
            }
            return;
        }
        if b.rise < 1.0 {
            return;
        }
        // hover around the dais
        let s = b.t * 0.35;
        b.pos = b.home + Vec3::new(s.cos() * 1.2, 0.0, s.sin() * 0.8);
        if b.stagger > 0.0 {
            b.stagger -= dt;
            return;
        }
        b.attack -= dt;
        let rage = 4 - b.hp; // 0..3
        if b.attack <= 0.0 {
            b.pattern += 1;
            let chest = b.pos + Vec3::Y * 3.2;
            let to = Vec3::new(hp_pos.x - chest.x, 0.0, hp_pos.z - chest.z).normalize_or_zero();
            let kind = if rage == 0 { 0 } else { b.pattern % (rage as usize + 1).min(3) };
            match kind {
                0 => {
                    let n = 3 + rage as usize;
                    for i in 0..n {
                        let a = (i as f32 - (n - 1) as f32 * 0.5) * 0.22;
                        let d = Vec3::new(to.x * a.cos() - to.z * a.sin(), 0.0, to.x * a.sin() + to.z * a.cos());
                        self.orbs.push(Orb { pos: chest, vel: d * (5.0 + rage as f32 * 0.4) + Vec3::new(0.0, -0.9, 0.0), life: 6.0 });
                    }
                    self.sfx.push(Sfx::Orb);
                }
                1 => {
                    for i in 0..(3 + rage) {
                        let off = if i == 0 { Vec3::ZERO } else { Vec3::new(self.rng.range(-3.0, 3.0), 0.0, self.rng.range(-3.0, 3.0)) };
                        let p = hp_pos + off;
                        self.pools.push(Pool { pos: Vec3::new(p.x, self.level.world.height_at(p.x, p.z), p.z), t: 0.0 });
                    }
                    self.sfx.push(Sfx::Pool);
                }
                _ => {
                    for i in 0..14 {
                        let a = i as f32 / 14.0 * std::f32::consts::TAU + b.t;
                        self.orbs.push(Orb { pos: chest, vel: Vec3::new(a.cos(), -0.2, a.sin()) * 3.6, life: 7.0 });
                    }
                    let home = b.home;
                    for k in 0..2 {
                        let a = b.t + k as f32 * 3.1;
                        let mut w = Wisp::new(home.x + a.cos() * 6.0, home.z + a.sin() * 6.0, 3.4, 4.0, [1.2, 0.9, 1.3]);
                        w.summoned = true;
                        self.level.wisps.push(w);
                    }
                    self.sfx.push(Sfx::BossRoar);
                }
            }
            b.attack = 2.8 - rage as f32 * 0.45;
        }
        // orbs
        let mut hit = None;
        let world = &self.level.world;
        for o in &mut self.orbs {
            o.life -= dt;
            o.pos += o.vel * dt;
            let g = world.height_at(o.pos.x, o.pos.z) + 0.8;
            if o.pos.y < g {
                o.pos.y = g;
                o.vel.y = 0.0;
            }
            let d = Vec3::new(o.pos.x - hp_pos.x, 0.0, o.pos.z - hp_pos.z).length();
            if d < 0.6 && (o.pos.y - (hp_pos.y + 0.8)).abs() < 1.2 {
                hit = Some(o.pos);
                o.life = 0.0;
            }
        }
        self.orbs.retain(|o| o.life > 0.0);
        for p in &mut self.pools {
            p.t += dt;
            if p.t > 1.3 && p.t - dt <= 1.3 {
                let d = Vec3::new(p.pos.x - hp_pos.x, 0.0, p.pos.z - hp_pos.z).length();
                if d < 1.25 {
                    hit = Some(p.pos);
                }
                for _ in 0..24 {
                    let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(2.0, 5.0), self.rng.range(-1.0, 1.0));
                    self.particles.spawn(Particle {
                        pos: p.pos + Vec3::new(self.rng.range(-0.8, 0.8), 0.1, self.rng.range(-0.8, 0.8)), vel: v, life: 0.8, max_life: 0.8, size0: 0.5, size1: 0.1,
                        color0: [0.2, 0.08, 0.35, 0.95], color1: [0.7, 0.4, 1.0, 0.0], square: true, additive: 0.3, intensity: 2.0, drag: 1.5, gravity: 4.0, sway: 0.0,
                    });
                }
            }
        }
        self.pools.retain(|p| p.t < 1.7);
        if let Some(p) = hit {
            self.hurt(p);
        }
    }

    fn update_objectives(&mut self, dt: f32) {
        if self.diorama || self.victory > 0.0 {
            return;
        }
        let _ = dt;
        let was = self.portal_open;
        self.portal_open = match self.level.id {
            0 => {
                let (lit, total) = self.lamp_count();
                lit == total
            }
            1 => self.level.thorns.as_ref().map_or(false, |t| t.open >= 1.0),
            2 => self.level.gate.as_ref().map_or(false, |g| g.sink >= 1.0),
            _ => false,
        };
        if self.portal_open && !was {
            self.sfx.push(Sfx::Portal);
            if self.level.id == 0 {
                self.toast("Todos os lampiões brilham! O Círculo do Amanhecer despertou.");
                let sc = self.circle_script();
                self.start_cutscene(sc, false);
            }
        }
        if self.portal_open && self.cutscene.is_none() {
            let p = self.level.portal;
            let h = self.hero.a.pos;
            if ((p.x - h.x).powi(2) + (p.z - h.z).powi(2)).sqrt() < 1.1 && (p.y - h.y).abs() < 1.5 {
                self.hero.a.pos = Vec3::new(p.x, h.y, p.z);
                let sc = self.ascend_script();
                self.start_cutscene(sc, false);
            }
        }
    }

    fn level_cleared(&mut self) {
        let id = self.level.id;
        let got = self.level.embers.iter().filter(|e| e.taken).count();
        self.save.embers[id] = self.save.embers[id].max(got);
        self.save.unlocked = self.save.unlocked.max((id + 2).min(LEVEL_COUNT));
        if id + 1 == LEVEL_COUNT {
            self.save.finished = true;
        }
        self.save.store();
    }

    // ------------------------------------------------------------------ particles

    fn burst(&mut self, p: Vec3, n: usize, col: [f32; 3]) {
        for _ in 0..n {
            let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.5, 2.0), self.rng.range(-1.0, 1.0)) * 2.0;
            self.particles.spawn(Particle {
                pos: p, vel: v, life: 0.9, max_life: 0.9, size0: 0.18, size1: 0.04, color0: [col[0], col[1], col[2], 1.0], color1: [col[0], col[1] * 0.5, col[2] * 0.3, 0.0],
                square: true, additive: 1.0, intensity: 5.0, drag: 1.5, gravity: 1.0, sway: 0.0,
            });
        }
    }

    fn dust_burst(&mut self, p: Vec3, n: usize, col: [f32; 3]) {
        for _ in 0..n {
            let v = Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(0.2, 0.8), self.rng.range(-1.0, 1.0)) * 1.5;
            self.particles.spawn(Particle {
                pos: p + Vec3::new(self.rng.range(-0.5, 0.5), 0.0, self.rng.range(-0.5, 0.5)), vel: v, life: 1.0, max_life: 1.0, size0: 0.35, size1: 0.9,
                color0: [col[0], col[1], col[2], 0.5], color1: [col[0], col[1], col[2], 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 2.0, gravity: 0.0, sway: 0.2,
            });
        }
    }

    fn emit_ambient(&mut self, dt: f32) {
        let r = &mut self.rng;
        let ps = &mut self.particles;
        let lv = &self.level;
        let cam = self.camera.target;
        if let Some(c) = lv.campfire {
            for _ in 0..3 {
                if r.chance(dt * 22.0) {
                    ps.spawn(Particle {
                        pos: c + Vec3::new(r.range(-0.25, 0.25), 0.25, r.range(-0.15, 0.15)), vel: Vec3::new(r.range(-0.2, 0.2), r.range(0.9, 1.6), 0.0), life: 0.8, max_life: 0.8,
                        size0: 0.55, size1: 0.1, color0: [1.0, 0.75, 0.25, 1.0], color1: [1.0, 0.15, 0.02, 0.0], square: false, additive: 1.0, intensity: 2.6, drag: 0.5, gravity: -0.4, sway: 0.0,
                    });
                }
            }
            if r.chance(dt * 7.0) {
                let l = r.range(1.4, 2.6);
                ps.spawn(Particle {
                    pos: c + Vec3::new(r.range(-0.2, 0.2), 0.5, 0.0), vel: Vec3::new(r.range(-0.5, 0.5), r.range(1.0, 2.2), r.range(-0.3, 0.3)), life: l, max_life: l,
                    size0: 0.09, size1: 0.04, color0: [1.0, 0.65, 0.2, 1.0], color1: [1.0, 0.3, 0.1, 0.0], square: true, additive: 1.0, intensity: 6.0, drag: 0.2, gravity: 0.0, sway: 0.4,
                });
            }
            if r.chance(dt * 4.0) {
                ps.spawn(Particle {
                    pos: c + Vec3::new(0.0, 1.0, 0.0), vel: Vec3::new(0.2, 0.9, 0.0), life: 3.0, max_life: 3.0,
                    size0: 0.5, size1: 1.8, color0: [0.35, 0.35, 0.38, 0.45], color1: [0.3, 0.3, 0.33, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 0.3, gravity: 0.0, sway: 0.5,
                });
            }
        }
        for ch in &lv.chimneys {
            if r.chance(dt * 2.2) {
                ps.spawn(Particle {
                    pos: *ch, vel: Vec3::new(0.25, 0.8, 0.0), life: 4.5, max_life: 4.5,
                    size0: 0.4, size1: 2.0, color0: [0.75, 0.75, 0.78, 0.5], color1: [0.7, 0.7, 0.75, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 0.2, gravity: 0.0, sway: 0.6,
                });
            }
        }
        if !lv.trees.is_empty() && lv.ambience != Ambience::Desert && r.chance(dt * 4.0) {
            let t = lv.trees[(r.next_u32() as usize) % lv.trees.len()];
            if (t - cam).length() < 30.0 {
                let col = if r.chance(0.5) { [0.4, 0.65, 0.2, 1.0] } else { [0.85, 0.5, 0.15, 1.0] };
                ps.spawn(Particle {
                    pos: t + Vec3::new(r.range(-1.5, 1.5), r.range(2.5, 4.5), r.range(-0.8, 0.8)), vel: Vec3::new(0.15, -0.5, 0.0), life: 7.0, max_life: 7.0,
                    size0: 0.11, size1: 0.11, color0: col, color1: col, square: true, additive: 0.0, intensity: 1.0, drag: 0.0, gravity: 0.0, sway: 1.6,
                });
            }
        }
        // lit braziers and lamps
        for b in &lv.braziers {
            if b.lit && r.chance(dt * 30.0) {
                ps.spawn(Particle {
                    pos: b.pos + Vec3::new(r.range(-0.4, 0.4), 1.55, r.range(-0.2, 0.2)), vel: Vec3::new(r.range(-0.2, 0.2), r.range(1.2, 2.2), 0.0), life: 0.7, max_life: 0.7,
                    size0: 0.6, size1: 0.1, color0: [1.0, 0.75, 0.3, 1.0], color1: [1.0, 0.2, 0.05, 0.0], square: false, additive: 1.0, intensity: 3.0, drag: 0.5, gravity: -0.4, sway: 0.0,
                });
            }
        }
        match lv.ambience {
            Ambience::Forest => {
                if r.chance(dt * 3.0) {
                    let p = cam + Vec3::new(r.range(-16.0, 16.0), 0.0, r.range(-12.0, 12.0));
                    let y = lv.world.height_at(p.x, p.z) + 0.3;
                    ps.spawn(Particle {
                        pos: Vec3::new(p.x, y, p.z), vel: Vec3::new(0.25, 0.02, 0.0), life: 9.0, max_life: 9.0, size0: 2.5, size1: 4.0,
                        color0: [0.6, 0.75, 0.85, 0.10], color1: [0.6, 0.75, 0.85, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 0.0, gravity: 0.0, sway: 0.2,
                    });
                }
            }
            Ambience::Desert => {
                for _ in 0..2 {
                    if r.chance(dt * 14.0) {
                        let p = cam + Vec3::new(r.range(-22.0, 6.0), r.range(0.2, 3.0), r.range(-14.0, 14.0));
                        ps.spawn(Particle {
                            pos: p, vel: Vec3::new(r.range(3.0, 5.0), r.range(-0.1, 0.2), r.range(-0.3, 0.3)), life: 3.5, max_life: 3.5, size0: 0.07, size1: 0.05,
                            color0: [0.95, 0.85, 0.6, 0.8], color1: [0.95, 0.85, 0.6, 0.0], square: true, additive: 0.0, intensity: 1.0, drag: 0.0, gravity: 0.0, sway: 0.8,
                        });
                    }
                }
            }
            Ambience::Summit => {
                for _ in 0..2 {
                    if r.chance(dt * 12.0) {
                        let p = cam + Vec3::new(r.range(-16.0, 16.0), r.range(-1.0, 1.0), r.range(-12.0, 12.0));
                        let (c0, add) = if r.chance(0.4) { ([0.8, 0.45, 1.0, 1.0], 1.0) } else { ([0.12, 0.08, 0.16, 0.8], 0.0) };
                        ps.spawn(Particle {
                            pos: p, vel: Vec3::new(r.range(-0.2, 0.2), r.range(0.5, 1.2), 0.0), life: 6.0, max_life: 6.0, size0: 0.09, size1: 0.06,
                            color0: c0, color1: [c0[0], c0[1], c0[2], 0.0], square: true, additive: add, intensity: 3.0, drag: 0.0, gravity: 0.0, sway: 0.6,
                        });
                    }
                }
            }
            Ambience::Town => {}
        }
        // wisp trails
        for w in &lv.wisps {
            if w.dead <= 0.0 && r.chance(dt * 10.0) {
                ps.spawn(Particle {
                    pos: w.pos + Vec3::new(r.range(-0.3, 0.3), 0.2, r.range(-0.2, 0.2)), vel: Vec3::new(0.0, 0.4, 0.0), life: 1.0, max_life: 1.0, size0: 0.35, size1: 0.05,
                    color0: [0.12, 0.06, 0.2, 0.7], color1: [0.3, 0.15, 0.5, 0.0], square: true, additive: 0.0, intensity: 1.0, drag: 0.5, gravity: 0.0, sway: 0.3,
                });
            }
        }
        // the open portal: a column of rising light
        if self.portal_open {
            let p = lv.portal;
            for _ in 0..3 {
                if r.chance(dt * 25.0) {
                    let a = r.range(0.0, 6.28);
                    let rr = r.range(0.0, 1.0);
                    ps.spawn(Particle {
                        pos: p + Vec3::new(a.cos() * rr, 0.1, a.sin() * rr), vel: Vec3::new(0.0, r.range(2.0, 4.0), 0.0), life: 1.6, max_life: 1.6, size0: 0.14, size1: 0.04,
                        color0: [1.0, 0.9, 0.55, 1.0], color1: [1.0, 0.6, 0.2, 0.0], square: true, additive: 1.0, intensity: 6.0, drag: 0.0, gravity: 0.0, sway: 0.2,
                    });
                }
            }
        }
        // thorns crumbling
        if let Some(t) = &lv.thorns {
            if t.open > 0.0 && t.open < 1.0 && r.chance(dt * 30.0) {
                let b = t.blocker;
                ps.spawn(Particle {
                    pos: Vec3::new(r.range(b[0], b[2]), 2.6, r.range(b[1], b[3])), vel: Vec3::new(0.0, 1.5, 0.0), life: 1.0, max_life: 1.0, size0: 0.15, size1: 0.05,
                    color0: [0.6, 0.4, 0.8, 1.0], color1: [1.0, 0.9, 0.6, 0.0], square: true, additive: 1.0, intensity: 3.0, drag: 0.5, gravity: 0.0, sway: 0.3,
                });
            }
        }
    }

    // ------------------------------------------------------------------ GPU sync / frame assembly

    /// Push changed geometry to the GPU (new level, moving blocks, gate).
    pub fn sync_gpu(&mut self, r: &mut Renderer) {
        if self.world_dirty {
            self.world_dirty = false;
            r.set_world(&self.level.world.terrain_mesh(), &self.level.world.water_mesh());
        }
        let mb = &mut self.dyn_mesh;
        mb.vertices.clear();
        mb.indices.clear();
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        for b in &self.level.blocks {
            let k = ease(b.t);
            let x = b.from.0 + (b.cell.0 as f32 - b.from.0) * k;
            let z = b.from.1 + (b.cell.1 as f32 - b.from.1) * k;
            let on_plate = self.level.plates.contains(&b.cell) && b.t >= 1.0;
            if on_plate {
                mb.cuboid_glow(Vec3::new(x + 0.04, 2.0, z + 0.04), Vec3::new(0.92, 0.95, 0.92), GOLD_RUNE, GOLD_RUNE, 2.2);
            } else {
                mb.cuboid_glow(Vec3::new(x + 0.04, 2.0, z + 0.04), Vec3::new(0.92, 0.95, 0.92), RUNE, DARK_STONE, 0.0);
            }
        }
        if let Some(g) = &self.level.gate {
            let glow = 1.0 + self.plates_pressed as f32 / self.level.plates.len().max(1) as f32 * 1.6;
            let y = g.base - g.sink * (g.height + 0.1);
            for &(x, z) in &g.cells {
                if g.sink < 1.0 {
                    mb.cuboid_glow(Vec3::new(x as f32 + 0.05, y, z as f32 + 0.1), Vec3::new(0.9, g.height, 0.8), SANDSTONE, GOLD_RUNE, glow);
                }
            }
        }
        r.set_dynamic(&self.dyn_mesh);
    }

    fn actor_sprite(&self, a: &Actor, tint: [f32; 3]) -> SpriteInstance {
        let right = self.camera.right_xz();
        let fwd = self.camera.forward_xz();
        let (name, flip);
        if a.dancer {
            name = format!("dancer_dance_{}", (a.anim * 3.0) as usize % 4);
            flip = false;
        } else {
            let (lx, ly) = (a.face.dot(right), a.face.dot(fwd));
            let (dir, fl) = if lx.abs() > ly.abs() { ("s", lx < 0.0) } else if ly > 0.0 { ("b", false) } else { ("f", false) };
            let frame = if a.moving { (a.anim * 6.0) as usize % 4 } else { 0 };
            name = format!("{}_{}_{}", a.style, dir, frame);
            flip = fl;
        }
        let bob = if a.dancer { ((a.anim * 6.0).sin().abs()) * 0.12 } else { 0.0 };
        levels::make_sprite(&self.sheet, &name, a.pos + Vec3::Y * bob, 15.0, flip, tint, 1.6, 0.0)
    }

    pub fn prepare(&mut self, w: u32, h: u32) {
        let sky = self.sky();
        let night = sky.night;
        let t = self.elapsed;
        let sheet = &self.sheet;
        let lv = &self.level;

        self.out_sprites.clear();
        self.out_sprites.extend_from_slice(&lv.sprites);
        for n in &lv.npcs {
            let s = self.actor_sprite(&n.actor, [1.0; 3]);
            self.out_sprites.push(s);
        }
        // hero (blinks while invulnerable)
        let show_hero = !matches!(self.screen, Screen::Title { .. } | Screen::Story { .. }) && (self.hero.invuln <= 0.0 || (t * 14.0) as i32 % 2 == 0);
        let lift = self.hero.lift;
        if show_hero && lift < 0.96 {
            let mut s = if self.hero.cast > 0.0 || lift > 0.0 {
                levels::make_sprite(sheet, &format!("hero_cast_{}", (t * 8.0) as usize % 2), self.hero.a.pos, 15.0, false, [1.0; 3], 1.6, 0.0)
            } else {
                self.actor_sprite(&self.hero.a, [1.0; 3])
            };
            if lift > 0.0 {
                s.pos[1] += lift * lift * 3.5;
                let k = 1.0 + lift * 2.5;
                s.tint = [k, k * 0.95, k * 0.8, 1.0];
            }
            self.out_sprites.push(s);
        }
        for l in &lv.lamps {
            let name = if l.lit { "lamp" } else { "lamp_off" };
            self.out_sprites.push(levels::make_sprite(sheet, name, l.pos, 12.0, false, [1.0; 3], if l.lit { 3.5 } else { 0.0 }, 0.0));
        }
        for e in &lv.embers {
            if !e.taken {
                let p = e.pos + Vec3::Y * (0.45 + (t * 2.5 + e.pos.x).sin() * 0.12);
                self.out_sprites.push(levels::make_sprite(sheet, "ember", p, 16.0, (t * 2.0 + e.pos.z) as i32 % 2 == 0, [1.0; 3], 2.5, 0.0));
            }
        }
        for s in &lv.seeds {
            if !s.taken {
                let p = s.pos + Vec3::Y * ((t * 2.0).sin() * 0.15);
                self.out_sprites.push(levels::make_sprite(sheet, "seed", p, 14.0, false, [1.0; 3], 3.0, 0.0));
            }
        }
        for w in &lv.wisps {
            if w.dead <= 0.0 {
                let f = (w.phase * 6.0) as usize % 4;
                let flick = if w.stun > 0.0 { 0.5 } else { 1.0 };
                let tint = [w.tint[0] * flick, w.tint[1] * flick, w.tint[2] * flick];
                self.out_sprites.push(levels::make_sprite(sheet, &format!("wisp_{f}"), w.pos, 16.0, w.pos.x > self.hero.a.pos.x, tint, 4.0, 0.0));
            }
        }
        for b in &lv.braziers {
            self.out_sprites.push(levels::make_sprite(sheet, if b.lit { "brazier_on" } else { "brazier_off" }, b.pos, 13.0, false, [1.0; 3], 3.0, 0.0));
        }
        if let Some(th) = &lv.thorns {
            if th.open < 1.0 {
                for s in &th.sprites {
                    let mut s = *s;
                    s.size[1] *= 1.0 - th.open;
                    s.pos[1] -= th.open * 0.3;
                    self.out_sprites.push(s);
                }
            }
        }
        if let Some(b) = &self.boss {
            if b.dying < 1.0 && b.rise > 0.0 {
                let f = (b.t * 5.0) as usize % 4;
                let mut s = levels::make_sprite(sheet, &format!("boss_{f}"), b.pos + Vec3::Y * ((b.t * 1.7).sin() * 0.3), 12.0, false, [1.0; 3], 3.0, 0.0);
                s.tint[3] = 1.0;
                if b.rise < 1.0 {
                    s.pos[1] -= (1.0 - b.rise) * 7.5;
                    let k = 0.3 + 0.7 * b.rise;
                    s.tint = [k, k, k, 1.0];
                }
                if b.hurt > 0.0 {
                    let k = 1.0 + b.hurt * 6.0;
                    s.tint = [k, k, k, 1.0];
                }
                if b.dying > 0.0 {
                    let k = 1.0 - b.dying;
                    s.size = [s.size[0] * (1.0 + b.dying * 0.3), s.size[1] * k];
                    s.tint = [1.0 + b.dying * 4.0, 1.0 + b.dying * 3.0, 1.0 + b.dying * 2.0, 1.0];
                }
                self.out_sprites.push(s);
            }
        }

        // ---- particles
        self.out_particles.clear();
        self.particles.write(&mut self.out_particles);
        let op = &mut self.out_particles;
        for l in &lv.lamps {
            if l.lit {
                let grow = (l.lit_t * 2.0).min(1.0);
                op.push(ParticleInstance { pos: [l.pos.x, l.pos.y + 2.4, l.pos.z + 0.15], size: 2.1 * grow, color: [1.0, 0.72, 0.38, 0.35 + 0.65 * night], params: [0.0, 1.0, 1.0 + 0.7 * night, 0.0] });
                if l.checkpoint {
                    op.push(ParticleInstance { pos: [l.pos.x, l.pos.y + 0.1, l.pos.z], size: 6.4 * grow, color: [1.0, 0.75, 0.4, 0.18], params: [0.0, 1.0, 1.0, 0.0] });
                }
            }
        }
        let flick = 1.0 + (t * 17.0).sin() * 0.08 + (t * 9.3).sin() * 0.06;
        if let Some(c) = lv.campfire {
            op.push(ParticleInstance { pos: [c.x, c.y + 0.6, c.z + 0.2], size: 4.2, color: [1.0, 0.5, 0.18, 0.55], params: [0.0, 1.0, 1.5 * flick, 0.0] });
        }
        for e in &lv.embers {
            if !e.taken {
                op.push(ParticleInstance { pos: [e.pos.x, e.pos.y + 0.8, e.pos.z], size: 1.3, color: [1.0, 0.55, 0.2, 0.5], params: [0.0, 1.0, 1.6, 0.0] });
            }
        }
        for s in &lv.seeds {
            if !s.taken {
                op.push(ParticleInstance { pos: [s.pos.x, s.pos.y + 0.55, s.pos.z], size: 2.6, color: [1.0, 0.85, 0.4, 0.7], params: [0.0, 1.0, 2.2, 0.0] });
            }
        }
        for w in &lv.wisps {
            if w.dead <= 0.0 {
                op.push(ParticleInstance { pos: [w.pos.x, w.pos.y + 0.7, w.pos.z], size: 2.0, color: [0.08, 0.03, 0.14, 0.55], params: [0.0, 0.0, 1.0, 0.0] });
            }
        }
        let fa = ((night - 0.4) / 0.6).clamp(0.0, 1.0);
        if fa > 0.0 {
            for (home, phase, speed) in &lv.fireflies {
                let s = t * speed + phase;
                let p = *home + Vec3::new(s.sin() * 0.9, (s * 1.7).sin() * 0.35, (s * 0.8).cos() * 0.9);
                let blink = (0.5 + 0.5 * (t * 2.2 + phase * 5.0).sin()).powf(2.0);
                op.push(ParticleInstance { pos: p.to_array(), size: 0.55, color: [0.9, 1.0, 0.35, 0.8 * blink * fa], params: [0.0, 1.0, 3.0, 0.0] });
                op.push(ParticleInstance { pos: p.to_array(), size: 0.09, color: [1.0, 1.0, 0.6, blink * fa], params: [1.0, 1.0, 8.0, 0.0] });
            }
        }
        if self.portal_open {
            let p = lv.portal;
            let pulse = 1.0 + (t * 3.0).sin() * 0.1;
            op.push(ParticleInstance { pos: [p.x, p.y + 1.0, p.z], size: 5.0 * pulse, color: [1.0, 0.85, 0.45, 0.6], params: [0.0, 1.0, 2.0, 0.0] });
        }
        for o in &self.orbs {
            op.push(ParticleInstance { pos: o.pos.to_array(), size: 1.5, color: [0.7, 0.3, 1.0, 0.8], params: [0.0, 1.0, 2.5, 0.0] });
            op.push(ParticleInstance { pos: o.pos.to_array(), size: 0.55, color: [0.04, 0.0, 0.08, 1.0], params: [0.0, 0.0, 1.0, 0.0] });
        }
        for p in &self.pools {
            let k = (p.t / 1.3).min(1.0);
            let erupt = p.t > 1.3;
            let col = if erupt { [0.8, 0.5, 1.0, 0.9] } else { [0.5, 0.15, 0.8, 0.25 + 0.5 * k] };
            for i in 0..10 {
                let a = i as f32 / 10.0 * std::f32::consts::TAU + t;
                let pp = p.pos + Vec3::new(a.cos() * 1.2, 0.08, a.sin() * 1.2);
                op.push(ParticleInstance { pos: pp.to_array(), size: 0.22, color: col, params: [1.0, 1.0, 3.0, 0.0] });
            }
            op.push(ParticleInstance { pos: [p.pos.x, p.pos.y + 0.05, p.pos.z], size: 2.6 * k, color: [0.05, 0.0, 0.1, 0.6 * k], params: [0.0, 0.0, 1.0, 0.0] });
        }
        for bm in &self.beams {
            let a = (1.0 - bm.t / 1.2).max(0.0);
            for i in 0..40 {
                let f = i as f32 / 39.0;
                let p = bm.from.lerp(bm.to, f) + Vec3::Y * (f * (1.0 - f) * 3.0);
                op.push(ParticleInstance { pos: p.to_array(), size: 0.9, color: [1.0, 0.8, 0.4, a], params: [0.0, 1.0, 4.0, 0.0] });
            }
        }
        if let Some(b) = &self.boss {
            if b.dying < 1.0 && b.rise > 0.3 {
                let pulse = (1.0 + (t * 4.0).sin() * 0.15) * b.rise;
                op.push(ParticleInstance { pos: [b.pos.x, b.pos.y + 3.2 - (1.0 - b.rise) * 7.5, b.pos.z + 0.3], size: 3.0 * pulse, color: [0.7, 0.35, 1.0, 0.7], params: [0.0, 1.0, 2.0, 0.0] });
                op.push(ParticleInstance { pos: [b.pos.x, b.pos.y + 3.5, b.pos.z - 0.3], size: 9.0, color: [0.06, 0.02, 0.1, 0.5], params: [0.0, 0.0, 1.0, 0.0] });
            }
        }
        // beam of light carrying the hero
        if self.hero.lift > 0.0 || self.hero.lift_dir != 0.0 {
            let hp = self.hero.a.pos;
            let k = if self.hero.lift_dir < 0.0 { self.hero.lift.max(0.3) } else { 0.4 + self.hero.lift * 0.6 };
            for i in 0..14 {
                let y = i as f32 * 0.9;
                op.push(ParticleInstance { pos: [hp.x, hp.y + y, hp.z], size: 1.8 - i as f32 * 0.05, color: [1.0, 0.88, 0.55, 0.5 * k], params: [0.0, 1.0, 2.2, 0.0] });
            }
            op.push(ParticleInstance { pos: [hp.x, hp.y + 0.1, hp.z], size: 3.5, color: [1.0, 0.85, 0.5, 0.5 * k], params: [0.0, 1.0, 2.0, 0.0] });
        }
        // hero lantern glow
        if show_hero {
            let hp = self.hero.a.pos;
            op.push(ParticleInstance { pos: [hp.x + 0.3, hp.y + 0.8, hp.z + 0.2], size: 0.9, color: [1.0, 0.8, 0.4, 0.25 + 0.4 * night], params: [0.0, 1.0, 1.6, 0.0] });
        }

        // ---- lights
        self.out_lights.clear();
        let ol = &mut self.out_lights;
        for l in &lv.lamps {
            if l.lit {
                ol.push(PointLight { pos: l.pos + Vec3::new(0.0, 2.3, 0.3), radius: 7.5, color: Vec3::new(1.0, 0.72, 0.4), intensity: (0.1 + 1.5 * night) * (l.lit_t * 2.0).min(1.0) });
            }
        }
        for d in &lv.door_lights {
            ol.push(PointLight { pos: *d, radius: 5.5, color: Vec3::new(1.0, 0.7, 0.35), intensity: 1.4 * night });
        }
        if let Some(c) = lv.campfire {
            ol.push(PointLight { pos: c + Vec3::new(0.0, 0.8, 0.0), radius: 11.0, color: Vec3::new(1.0, 0.55, 0.22), intensity: 3.4 * flick });
        }
        for &(p, c, r) in &lv.glows {
            ol.push(PointLight { pos: p, radius: r, color: c, intensity: 1.2 });
        }
        for s in &lv.seeds {
            if !s.taken {
                ol.push(PointLight { pos: s.pos + Vec3::Y * 0.6, radius: 6.0, color: Vec3::new(1.0, 0.85, 0.45), intensity: 2.2 });
            }
        }
        for b in &lv.braziers {
            if b.lit {
                ol.push(PointLight { pos: b.pos + Vec3::Y * 2.0, radius: 11.0, color: Vec3::new(1.0, 0.6, 0.25), intensity: 3.2 * flick });
            } else if b.charge > 0.0 {
                ol.push(PointLight { pos: b.pos + Vec3::Y * 2.0, radius: 6.0, color: Vec3::new(1.0, 0.6, 0.25), intensity: 2.0 * b.charge });
            }
        }
        if let Some(b) = &self.boss {
            if b.dying < 1.0 && b.rise > 0.0 {
                ol.push(PointLight { pos: b.pos + Vec3::Y * 3.2 + Vec3::Z, radius: 12.0, color: Vec3::new(0.7, 0.3, 1.0), intensity: (2.0 + (t * 4.0).sin() * 0.4) * b.rise });
            }
        }
        if self.portal_open {
            ol.push(PointLight { pos: lv.portal + Vec3::Y * 1.5, radius: 9.0, color: Vec3::new(1.0, 0.85, 0.5), intensity: 3.0 });
        }
        for &p in &lv.plates {
            if lv.blocks.iter().any(|b| b.cell == p && b.t >= 1.0) {
                ol.push(PointLight { pos: Vec3::new(p.0 as f32 + 0.5, 3.4, p.1 as f32 + 0.5), radius: 5.0, color: Vec3::new(1.0, 0.8, 0.4), intensity: 2.0 });
            }
        }
        if show_hero {
            let hp = self.hero.a.pos;
            ol.push(PointLight { pos: hp + Vec3::new(0.2, 1.3, 0.4), radius: 5.5, color: Vec3::new(1.0, 0.78, 0.45), intensity: 0.25 + 1.3 * night });
        }
        for l in &mut self.level.lamps {
            if l.lit {
                l.lit_t += 1.0 / 60.0;
            }
        }

        self.render_cam = self.camera.clone();
        if self.shake > 0.0 {
            let t = self.elapsed * 40.0;
            self.render_cam.target += Vec3::new(t.sin(), (t * 1.3).cos() * 0.5, (t * 0.7).cos()) * self.shake * 0.18;
        }
        self.draw_ui(w, h);
    }

    pub fn frame_data(&self) -> FrameData<'_> {
        FrameData {
            camera: &self.render_cam,
            sky: self.sky(),
            time: self.elapsed,
            lights: &self.out_lights,
            sprites: &self.out_sprites,
            particles: &self.out_particles,
            post: PostSettings {
                dof: self.settings.dof,
                bloom: self.settings.bloom,
                shadows: self.settings.shadows,
                vignette: if self.settings.vignette { 0.55 } else { 0.0 },
                bloom_intensity: 0.55,
                saturation: if matches!(self.screen, Screen::Dead) { 0.35 } else { 1.12 },
                contrast: 1.06,
            },
            eclipse: self.eclipse,
            fade: self.fade,
            flash: self.flash,
            ui: &self.ui.verts,
            world_center: self.level.center,
            world_radius: self.level.radius,
            focus: if matches!(self.screen, Screen::Playing | Screen::Paused { .. } | Screen::Dead | Screen::Clear) { Some(self.hero.a.pos) } else { None },
        }
    }

    pub fn title(&self, fps: f32) -> String {
        format!("A Última Chama - OCTO-ENGINE | {:.0} fps", fps)
    }

    // ------------------------------------------------------------------ UI

    fn draw_ui(&mut self, w: u32, h: u32) {
        self.ui.begin(w, h);
        let screen = self.screen;
        match screen {
            Screen::Title { sel, levels } => self.ui_title(sel, levels),
            Screen::Story { page } => self.ui_story(page),
            Screen::Playing if self.cutscene.is_some() => self.ui_cinema(),
            Screen::Playing => self.ui_hud(),
            Screen::Paused { sel } => {
                self.ui_hud();
                self.ui_pause(sel);
            }
            Screen::Clear => self.ui_clear(),
            Screen::Dead => self.ui_dead(),
            Screen::Ending => self.ui_ending(),
        }
        if self.help {
            self.ui_help();
        }
    }

    fn ui_title(&mut self, sel: usize, levels: bool) {
        if self.reel_endcard {
            self.ui_endcard();
            return;
        }
        let title_items: Vec<String> = self.title_items().iter().map(|i| i.0.to_string()).collect();
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.02, 0.01, 0.05, 0.25]);
        let t = self.elapsed;
        let glow = 0.85 + (t * 2.0).sin() * 0.15;
        let ty = h * 0.16;
        ui.text_center(w * 0.5, ty - ui.line_h(1.0) * 1.2, "OCTO-ENGINE apresenta", 1.0, ui::DIM);
        ui.text_center(w * 0.5, ty, "A ÚLTIMA CHAMA", 5.0, [1.0, 0.78 * glow, 0.35 * glow, 1.0]);
        ui.text_center(w * 0.5, ty + ui.line_h(5.0) + 2.0 * s, "Uma aventura HD-2D em quatro fases", 1.0, [0.95, 0.9, 0.82, 1.0]);
        let items: Vec<String> = if levels {
            let mut v: Vec<String> = (0..self.save.unlocked)
                .map(|i| {
                    let (n, _) = levels::level_name(i);
                    format!("Fase {} - {}   ✦ {}", ["I", "II", "III", "IV"][i], n, self.save.embers[i])
                })
                .collect();
            v.push("Voltar".into());
            v
        } else {
            title_items
        };
        let lh = ui.line_h(1.5);
        let pw = items.iter().map(|i| ui.measure(i, 1.5)).fold(0.0, f32::max) + 24.0 * s;
        let ph = lh * items.len() as f32 + 12.0 * s;
        let (px, py) = (w * 0.5 - pw * 0.5, h * 0.55);
        ui.panel(px, py, pw, ph, 0.9);
        for (i, it) in items.iter().enumerate() {
            let y = py + 6.0 * s + i as f32 * lh;
            let col = if i == sel { ui::GOLD } else { ui::WHITE };
            let tw = ui.measure(it, 1.5);
            ui.text_sh(w * 0.5 - tw * 0.5, y + 2.0 * s, it, 1.5, col);
            if i == sel {
                let bob = (t * 6.0).sin() * s;
                ui.text(w * 0.5 - tw * 0.5 - 10.0 * s + bob, y + 2.0 * s, "▶", 1.5, ui::GOLD);
            }
        }
        let hint = "W/S ou setas: escolher   ESPAÇO: confirmar   H: controles";
        ui.text_center(w * 0.5, h - ui.line_h(1.0) * 2.0, hint, 1.0, ui::DIM);
        if self.save.finished {
            ui.text_center(w * 0.5, py + ph + 6.0 * s, "★ Campanha concluída ★", 1.0, ui::GOLD);
        }
    }

    /// Closing card of the trailer.
    fn ui_endcard(&mut self) {
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        if self.reel_opener {
            ui.rect(0.0, 0.0, w, h, [0.02, 0.01, 0.05, 0.2]);
            let ty = h * 0.32;
            ui.text_center(w * 0.5, ty - ui.line_h(1.2) * 1.3, "OCTO-ENGINE apresenta", 1.2, ui::DIM);
            ui.text_center(w * 0.5, ty, "A ÚLTIMA CHAMA", 6.0, [1.0, 0.8, 0.38, 1.0]);
            ui.text_center(w * 0.5, ty + ui.line_h(6.0) + 4.0 * s, "Uma aventura HD-2D feita em Rust", 1.6, ui::WHITE);
            return;
        }
        ui.rect(0.0, 0.0, w, h, [0.02, 0.01, 0.05, 0.45]);
        let ty = h * 0.2;
        ui.text_center(w * 0.5, ty, "A ÚLTIMA CHAMA", 5.0, [1.0, 0.8, 0.38, 1.0]);
        let mut y = ty + ui.line_h(5.0) + 6.0 * s;
        for (l, sz, c) in [
            ("Uma aventura HD-2D em quatro fases", 1.6, ui::WHITE),
            ("Feito do zero em Rust + wgpu", 1.3, ui::DIM),
            ("Arte, fases, fonte e música 100% procedurais: nenhum arquivo de asset", 1.3, ui::DIM),
        ] {
            ui.text_center(w * 0.5, y, l, sz, c);
            y += ui.line_h(sz) * 1.2;
        }
        let link = "github.com/lucianoo6/a-ultima-chama";
        let lw = ui.measure(link, 1.6) + 28.0 * s;
        let py = h * 0.66;
        ui.panel(w * 0.5 - lw * 0.5, py, lw, ui.line_h(1.0) + ui.line_h(1.6) + 16.0 * s, 0.95);
        ui.text_center(w * 0.5, py + 6.0 * s, "Baixe grátis para Windows e Linux", 1.0, ui::GOLD);
        ui.text_center(w * 0.5, py + 8.0 * s + ui.line_h(1.0), link, 1.6, ui::WHITE);
    }

    fn ui_story(&mut self, page: usize) {
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.01, 0.0, 0.03, 0.72]);
        let lines = ui.wrap(STORY[page], 2.0, w * 0.7);
        let lh = ui.line_h(2.0) * 1.15;
        let y0 = h * 0.5 - lines.len() as f32 * lh * 0.5;
        for (i, l) in lines.iter().enumerate() {
            ui.text_center(w * 0.5, y0 + i as f32 * lh, l, 2.0, [0.96, 0.92, 0.84, 1.0]);
        }
        let dots: String = (0..STORY.len()).map(|i| if i == page { '◆' } else { '·' }).collect();
        ui.text_center(w * 0.5, h * 0.8, &dots, 1.5, ui::GOLD);
        if (self.elapsed * 2.0) as i32 % 2 == 0 {
            ui.text_center(w * 0.5, h - 22.0 * s, "ESPAÇO para continuar", 1.0, ui::DIM);
        }
    }

    fn ui_hud(&mut self) {
        let lv_id = self.level.id;
        let diorama = self.diorama;
        let (lit, total) = self.lamp_count();
        let seeds = (self.level.seeds.iter().filter(|x| x.taken).count(), self.level.seeds.len());
        let embers = (self.level.embers.iter().filter(|x| x.taken).count(), self.level.embers.len());
        let interact = self.nearest_interactable();
        let hero = self.hero.a.pos;
        let vp = self.camera.view_proj();
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        let m = 8.0 * s;

        if diorama {
            ui.panel(m, m, ui.measure("[ ] hora   T pausar tempo   5 acelerar", 1.0) + 12.0 * s, ui.line_h(1.0) * 3.0 + 8.0 * s, 0.8);
            ui.text_sh(m + 6.0 * s, m + 5.0 * s, "MODO DIORAMA", 1.0, ui::GOLD);
            ui.text_sh(m + 6.0 * s, m + 5.0 * s + ui.line_h(1.0), "[ ] hora   T pausar tempo   5 acelerar", 1.0, ui::WHITE);
            let hh = self.time_of_day;
            ui.text_sh(m + 6.0 * s, m + 5.0 * s + ui.line_h(1.0) * 2.0, &format!("{:02}:{:02}   H ajuda   ESC menu", hh as u32, (hh.fract() * 60.0) as u32), 1.0, ui::DIM);
            self.ui_minimap();
            return;
        }
        // hearts
        let mut x = m;
        for i in 0..MAX_HP {
            let full = i < self.hero.hp;
            let c = if full { [0.95, 0.25, 0.3, 1.0] } else { [0.35, 0.25, 0.3, 0.9] };
            x += ui.text_sh(x, m, if full { "♥" } else { "♡" }, 2.0, c) + 3.0 * s;
        }
        // flare cooldown
        if lv_id > 0 {
            let y = m + ui.line_h(2.0);
            let ready = self.hero.flare_cd <= 0.0;
            let k = 1.0 - self.hero.flare_cd / FLARE_CD;
            ui.text_sh(m, y, "✦", 1.5, if ready { ui::GOLD } else { ui::DIM });
            let bw = 40.0 * s;
            ui.rect(m + 10.0 * s, y + 6.0 * s, bw, 4.0 * s, [0.0, 0.0, 0.0, 0.6]);
            ui.rect(m + 10.0 * s, y + 6.0 * s, bw * k, 4.0 * s, if ready { [1.0, 0.8, 0.35, 1.0] } else { [0.6, 0.5, 0.4, 1.0] });
            ui.text_sh(m + 14.0 * s + bw, y + 3.0 * s, if ready { "F CLARÃO" } else { "..." }, 1.0, if ready { ui::WHITE } else { ui::DIM });
        }
        // objective
        let obj = match lv_id {
            0 if !self.portal_open => format!("Acenda os lampiões  {lit}/{total}"),
            0 => "Suba ao Círculo do Amanhecer (norte)".into(),
            1 if seeds.0 < seeds.1 => format!("Recupere as Sementes de Luz  {}/{}", seeds.0, seeds.1),
            1 => "Entre no santuário ao norte".into(),
            2 if !self.portal_open => format!("Ative as placas do sol  {}/{}", self.plates_pressed, self.level.plates.len()),
            2 => "Entre no Templo do Sol".into(),
            _ => {
                let lit_b = self.level.braziers.iter().filter(|b| b.lit).count();
                format!("Acenda os braseiros  {lit_b}/4")
            }
        };
        let ow = ui.measure(&obj, 1.0) + 22.0 * s;
        let oy = m + ui.line_h(2.0) + if lv_id > 0 { ui.line_h(1.5) + 2.0 * s } else { 0.0 };
        ui.panel(m, oy, ow, ui.line_h(1.0) + 8.0 * s, 0.75);
        ui.text_sh(m + 5.0 * s, oy + 4.0 * s, "▶", 1.0, ui::GOLD);
        ui.text_sh(m + 13.0 * s, oy + 4.0 * s, &obj, 1.0, ui::WHITE);
        // top-right: phase + embers
        let (name, _) = levels::level_name(lv_id);
        let label = format!("Fase {} · {}", ["I", "II", "III", "IV"][lv_id], name);
        ui.text_sh(w - m - ui.measure(&label, 1.0), m, &label, 1.0, ui::DIM);
        if embers.1 > 0 {
            let e = format!("✦ {}/{}", embers.0, embers.1);
            ui.text_sh(w - m - ui.measure(&e, 1.5), m + ui.line_h(1.0), &e, 1.5, [1.0, 0.65, 0.3, 1.0]);
        }
        let mut hy = m + ui.line_h(1.0) + if embers.1 > 0 { ui.line_h(1.5) } else { 0.0 };
        for t in [if lv_id == 2 && !self.portal_open { "X reinicia os blocos" } else { "" }, "H ajuda · N mapa"] {
            if !t.is_empty() {
                ui.text_sh(w - m - ui.measure(t, 1.0), hy, t, 1.0, ui::DIM);
                hy += ui.line_h(1.0);
            }
        }
        // boss bar
        if let Some(b) = &self.boss {
            if b.dying <= 0.0 && b.rise >= 1.0 {
                let bw = w * 0.4;
                let (bx, by) = (w * 0.5 - bw * 0.5, h - 30.0 * s);
                ui.text_center(w * 0.5, by - ui.line_h(1.0) - 2.0 * s, "O DEVORADOR DE SÓIS", 1.0, [0.85, 0.65, 1.0, 1.0]);
                ui.rect(bx - s, by - s, bw + 2.0 * s, 7.0 * s, [0.85, 0.68, 0.36, 1.0]);
                ui.rect(bx, by, bw, 5.0 * s, [0.05, 0.02, 0.08, 1.0]);
                ui.rect(bx, by, bw * b.hp as f32 / 4.0, 5.0 * s, [0.6, 0.25, 0.95, 1.0]);
                for k in 1..4 {
                    ui.rect(bx + bw * k as f32 / 4.0, by, s, 5.0 * s, [0.0, 0.0, 0.0, 1.0]);
                }
            }
        }
        // interaction prompt above the target
        if self.dialog.is_none() {
            let (label, pos) = match interact {
                Some(Interact::Npc(i)) => ("Conversar", self.level.npcs[i].actor.pos + Vec3::Y * 2.2),
                Some(Interact::Lamp(i)) => ("Acender", self.level.lamps[i].pos + Vec3::Y * 3.0),
                Some(Interact::Sign(i)) => ("Ler", self.level.signs[i].pos + Vec3::Y * 1.8),
                None => ("", Vec3::ZERO),
            };
            if !label.is_empty() {
                if let Some((sx, sy)) = ui.project(&vp, pos) {
                    let txt = format!("ESPAÇO {label}");
                    let tw = ui.measure(&txt, 1.0) + 10.0 * s;
                    ui.panel(sx - tw * 0.5, sy - 8.0 * s, tw, ui.line_h(1.0) + 6.0 * s, 0.85);
                    ui.text_sh(sx - tw * 0.5 + 5.0 * s, sy - 5.0 * s, &txt, 1.0, ui::WHITE);
                }
            }
            for b in &self.level.braziers {
                if !b.lit && (b.pos - hero).length() < 2.0 {
                    if let Some((sx, sy)) = ui.project(&vp, b.pos + Vec3::Y * 2.6) {
                        let txt = "SEGURE ESPAÇO";
                        let tw = ui.measure(txt, 1.0) + 10.0 * s;
                        ui.panel(sx - tw * 0.5, sy - 8.0 * s, tw, ui.line_h(1.0) + 12.0 * s, 0.85);
                        ui.text_sh(sx - tw * 0.5 + 5.0 * s, sy - 5.0 * s, txt, 1.0, ui::WHITE);
                        let bw = tw - 10.0 * s;
                        ui.rect(sx - bw * 0.5, sy + 6.0 * s, bw, 3.0 * s, [0.0, 0.0, 0.0, 0.8]);
                        ui.rect(sx - bw * 0.5, sy + 6.0 * s, bw * b.charge.min(1.0), 3.0 * s, [1.0, 0.7, 0.3, 1.0]);
                    }
                }
            }
        }
        // toast
        if let Some((txt, tl)) = &self.toast {
            let a = (tl * 2.0).min(1.0);
            let tw = ui.measure(txt, 1.0) + 16.0 * s;
            let y = h * 0.70;
            ui.panel(w * 0.5 - tw * 0.5, y, tw, ui.line_h(1.0) + 8.0 * s, a);
            ui.text_center(w * 0.5, y + 4.0 * s, txt, 1.0, ui::with_alpha(ui::WHITE, a));
        }
        // phase title card
        if self.card > 0.0 {
            let a = self.card.min(1.0) * ((4.0 - self.card) * 2.0).clamp(0.0, 1.0);
            let (name, sub) = levels::level_name(lv_id);
            let cy = h * 0.34;
            ui.rect(0.0, cy - 8.0 * s, w, ui.line_h(3.0) + ui.line_h(1.2) + 18.0 * s, [0.0, 0.0, 0.0, 0.45 * a]);
            ui.text_center(w * 0.5, cy, &format!("FASE {} · {}", ["I", "II", "III", "IV"][lv_id], name), 3.0, ui::with_alpha(ui::GOLD, a));
            ui.text_center(w * 0.5, cy + ui.line_h(3.0) + 2.0 * s, sub, 1.2, ui::with_alpha([0.95, 0.9, 0.82, 1.0], a));
        }
        // control hint during the first seconds of the first phase
        if lv_id == 0 && self.level_time < 25.0 && self.dialog.is_none() && self.caption.is_none() {
            let hint = "WASD mover · SHIFT correr · ESPAÇO interagir · Q/E girar câmera · H todos os controles";
            ui.text_center(w * 0.5, h - 16.0 * s, hint, 1.0, ui::with_alpha(ui::DIM, ((25.0 - self.level_time) / 3.0).min(1.0)));
        }
        let bars = self.bars;
        if bars > 0.01 {
            self.ui_bars(bars);
        }
        if self.dialog.is_none() {
            self.ui_minimap();
        }
        self.ui_dialog();
        if let Some(c) = self.caption.clone() {
            let a = (self.level_time * 2.0).min(1.0);
            let ui = &mut self.ui;
            let s = ui.scale;
            let cw = ui.measure(&c, 1.5) + 22.0 * s;
            let (x, y) = (ui.w * 0.5 - cw * 0.5, 8.0 * s);
            ui.panel(x, y, cw, ui.line_h(1.5) + 10.0 * s, a);
            ui.text_center(ui.w * 0.5, y + 5.0 * s, &c, 1.5, ui::with_alpha(ui::GOLD, a));
        }
    }

    fn ui_bars(&mut self, k: f32) {
        let ui = &mut self.ui;
        let bh = ui.h * 0.11 * k;
        ui.rect(0.0, 0.0, ui.w, bh, [0.0, 0.0, 0.0, 1.0]);
        ui.rect(0.0, ui.h - bh, ui.w, bh, [0.0, 0.0, 0.0, 1.0]);
    }

    /// Cutscene overlay: cinema bars, dialogue and the skip hint.
    fn ui_cinema(&mut self) {
        let k = self.bars;
        self.ui_bars(k);
        let ui = &mut self.ui;
        let (w, s) = (ui.w, ui.scale);
        let a = k * if (self.elapsed * 1.5) as i32 % 2 == 0 { 0.9 } else { 0.6 };
        let t = "ESC pular";
        ui.text_sh(w - 8.0 * s - ui.measure(t, 1.0), 6.0 * s, t, 1.0, ui::with_alpha(ui::DIM, a));
        self.ui_dialog();
    }

    fn ui_dialog(&mut self) {
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        // dialogue box
        if let Some(d) = self.dialog.as_ref() {
            if let Some((who, txt)) = d.lines.front() {
                let bw = (w * 0.72).min(560.0 * s);
                let bx = w * 0.5 - bw * 0.5;
                let lines = ui.wrap(txt, 1.5, bw - 24.0 * s);
                let lh = ui.line_h(1.5);
                let bh = lh * lines.len().max(2) as f32 + 22.0 * s;
                let by = h - bh - 16.0 * s;
                ui.panel(bx, by, bw, bh, 0.95);
                let nw = ui.measure(who, 1.0) + 14.0 * s;
                ui.panel(bx + 10.0 * s, by - ui.line_h(1.0) - 4.0 * s, nw, ui.line_h(1.0) + 6.0 * s, 1.0);
                ui.text_sh(bx + 17.0 * s, by - ui.line_h(1.0) - 1.0 * s, who, 1.0, ui::GOLD);
                let mut left = d.shown as usize;
                for (i, l) in lines.iter().enumerate() {
                    let n = l.chars().count();
                    let part: String = l.chars().take(left).collect();
                    left = left.saturating_sub(n + 1);
                    ui.text_sh(bx + 12.0 * s, by + 10.0 * s + i as f32 * lh, &part, 1.5, [0.97, 0.94, 0.88, 1.0]);
                }
                let total: usize = txt.chars().count();
                if d.shown as usize >= total && (self.elapsed * 3.0) as i32 % 2 == 0 {
                    ui.text(bx + bw - 14.0 * s, by + bh - 12.0 * s, "▶", 1.0, ui::GOLD);
                }
            }
        }
    }

    /// Circular minimap centred on the hero, rotating with the camera.
    fn ui_minimap(&mut self) {
        if !self.minimap || self.map_colors.is_empty() {
            return;
        }
        let t = self.elapsed;
        let lv = &self.level;
        let hp = self.hero.a.pos;
        let right = self.camera.right_xz();
        let fwd = self.camera.forward_xz();
        // markers: (world pos, colour, size, clamp to the rim when far away)
        let mut marks: Vec<(Vec3, ui::Color, f32, bool)> = Vec::new();
        let pulse = 0.75 + 0.25 * (t * 5.0).sin();
        for n in &lv.npcs {
            marks.push((n.actor.pos, [0.45, 0.75, 1.0, 1.0], 2.5, false));
        }
        for l in &lv.lamps {
            if l.lit {
                marks.push((l.pos, [1.0, 0.95, 0.6, 1.0], 2.0, false));
            } else {
                marks.push((l.pos, [1.0, 0.55, 0.15, pulse], 3.0, l.goal));
            }
        }
        for sd in &lv.seeds {
            if !sd.taken {
                marks.push((sd.pos, [1.0, 0.9, 0.4, pulse], 3.5, true));
            }
        }
        for b in &lv.braziers {
            marks.push((b.pos, if b.lit { [1.0, 0.9, 0.5, 1.0] } else { [1.0, 0.45, 0.1, pulse] }, 3.2, !b.lit));
        }
        for &(x, z) in &lv.plates {
            marks.push((Vec3::new(x as f32 + 0.5, 2.0, z as f32 + 0.5), [1.0, 0.8, 0.3, 1.0], 2.6, false));
        }
        for b in &lv.blocks {
            marks.push((Vec3::new(b.cell.0 as f32 + 0.5, 2.0, b.cell.1 as f32 + 0.5), [0.55, 0.35, 0.9, 1.0], 2.6, false));
        }
        for sg in &lv.signs {
            marks.push((sg.pos, [0.7, 0.5, 0.3, 1.0], 2.0, false));
        }
        for w in &lv.wisps {
            if w.dead <= 0.0 {
                marks.push((w.pos, [0.75, 0.3, 1.0, 1.0], 2.4, false));
            }
        }
        if let Some(b) = &self.boss {
            if b.dying <= 0.0 && b.rise >= 1.0 {
                marks.push((b.pos, [0.8, 0.35, 1.0, pulse], 5.0, true));
            }
        }
        if self.portal_open {
            marks.push((lv.portal, [1.0, 1.0, 0.85, pulse], 4.0, true));
        }
        let face = self.hero.a.face;
        let colors = &self.map_colors;
        let world = &lv.world;
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        let r = 40.0 * s;
        let (cx, cy) = (w - 8.0 * s - r - 4.0 * s, h - 8.0 * s - r - 4.0 * s);
        let view = 14.0f32;
        let cs = r / view;
        let to_screen = |x: f32, z: f32| -> [f32; 2] {
            let (dx, dz) = (x - hp.x, z - hp.z);
            [cx + (dx * right.x + dz * right.z) * cs, cy - (dx * fwd.x + dz * fwd.z) * cs]
        };
        ui.ring(cx + s, cy + s, 0.0, r + 3.0 * s, [0.0, 0.0, 0.0, 0.4]);
        ui.ring(cx, cy, 0.0, r + 1.0 * s, [0.04, 0.03, 0.08, 0.9]);
        let (hx, hz) = (hp.x.floor() as i32, hp.z.floor() as i32);
        let vr = view as i32 + 1;
        for z in hz - vr..=hz + vr {
            for x in hx - vr..=hx + vr {
                if !world.in_bounds(x, z) {
                    continue;
                }
                let (fx, fz) = (x as f32, z as f32);
                let d = ((fx + 0.5 - hp.x).powi(2) + (fz + 0.5 - hp.z).powi(2)).sqrt();
                if d > view - 0.6 {
                    continue;
                }
                let mut c = colors[world.idx(x as usize, z as usize)];
                c[3] = 0.92;
                ui.quad_pts([to_screen(fx, fz), to_screen(fx + 1.0, fz), to_screen(fx + 1.0, fz + 1.0), to_screen(fx, fz + 1.0)], c);
            }
        }
        for (p, c, size, clamp) in marks {
            let [mut sx, mut sy] = to_screen(p.x, p.z);
            let (dx, dy) = (sx - cx, sy - cy);
            let dist = (dx * dx + dy * dy).sqrt();
            let edge = r - 3.0 * s;
            if dist > edge {
                if !clamp {
                    continue;
                }
                sx = cx + dx / dist * edge;
                sy = cy + dy / dist * edge;
            }
            let hs = size * s * 0.5;
            ui.rect(sx - hs - s, sy - hs - s, hs * 2.0 + 2.0 * s, hs * 2.0 + 2.0 * s, [0.0, 0.0, 0.0, 0.7 * c[3]]);
            ui.rect(sx - hs, sy - hs, hs * 2.0, hs * 2.0, c);
        }
        // the hero: an arrow pointing where Lio faces
        let f2 = {
            let v = [face.x * right.x + face.z * right.z, -(face.x * fwd.x + face.z * fwd.z)];
            let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(0.001);
            [v[0] / l, v[1] / l]
        };
        let n = [-f2[1], f2[0]];
        let a = 5.5 * s;
        let pt = |u: f32, v: f32| [cx + f2[0] * u + n[0] * v, cy + f2[1] * u + n[1] * v];
        ui.quad_pts([pt(a + s, 0.0), pt(-a * 0.8, a * 0.9), pt(-a * 0.3, 0.0), pt(-a * 0.8, -a * 0.9)], [0.0, 0.0, 0.0, 0.8]);
        ui.quad_pts([pt(a, 0.0), pt(-a * 0.6, a * 0.7), pt(-a * 0.25, 0.0), pt(-a * 0.6, -a * 0.7)], [1.0, 1.0, 1.0, 1.0]);
        // frame and north marker
        ui.ring(cx, cy, r, r + 2.0 * s, [0.85, 0.68, 0.36, 1.0]);
        // world north is -Z
        let north = [-right.z, fwd.z];
        let nl = (north[0] * north[0] + north[1] * north[1]).sqrt().max(0.001);
        let (nx, ny) = (cx + north[0] / nl * (r + 1.0 * s), cy + north[1] / nl * (r + 1.0 * s));
        ui.ring(nx, ny, 0.0, 6.0 * s, [0.06, 0.05, 0.11, 1.0]);
        ui.ring(nx, ny, 5.0 * s, 6.0 * s, [0.85, 0.68, 0.36, 1.0]);
        let nw = ui.measure("N", 1.0);
        ui.text(nx - nw * 0.5, ny - 6.5 * s, "N", 1.0, ui::GOLD);
    }

    fn ui_help(&mut self) {
        let tip = match (self.diorama, self.level.id) {
            (true, _) => "Modo diorama: [ ] muda a hora, T pausa o tempo, 5 acelera o dia.",
            (_, 0) => "Fale com os moradores e procure os lampiões apagados (laranja no mapa).",
            (_, 1) => "Lampiões acesos afastam os espectros e viram ponto de retorno.",
            (_, 2) => "Os pilares param as pedras. Planeje o caminho antes de empurrar.",
            _ => "As poças roxas explodem após um instante: saia de cima delas!",
        };
        let rows: &[(&str, &str)] = &[
            ("WASD / setas", "Mover"),
            ("Shift", "Correr"),
            ("Espaço / Enter", "Interagir, conversar, avançar diálogo"),
            ("Segurar Espaço", "Acender braseiros (Fase IV)"),
            ("F", "Clarão: dissipa espectros e orbes"),
            ("X", "Reiniciar os blocos (Fase III)"),
            ("Q / E", "Girar a câmera"),
            ("R / G", "Inclinar a câmera"),
            ("Roda do mouse, + / -", "Zoom"),
            ("Botão direito + arrastar", "Orbitar a câmera"),
            ("N", "Mostrar / ocultar o minimapa"),
            ("Esc / P", "Pausa"),
            ("1  2  3  4", "Profundidade, brilho, sombras, vinheta"),
            ("F11 · M", "Tela cheia · ligar/desligar som"),
        ];
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.02, 0.6]);
        let lh = ui.line_h(1.0) * 1.15;
        let kw = rows.iter().map(|r| ui.measure(r.0, 1.0)).fold(0.0, f32::max);
        let vw = rows.iter().map(|r| ui.measure(r.1, 1.0)).fold(0.0, f32::max);
        let tip_lines = ui.wrap(tip, 1.0, kw + vw + 16.0 * s);
        let pw = kw + vw + 40.0 * s;
        let ph = ui.line_h(2.2) + lh * rows.len() as f32 + lh * (tip_lines.len() as f32 + 2.5) + 14.0 * s;
        let (px, py) = (w * 0.5 - pw * 0.5, (h * 0.5 - ph * 0.5).max(4.0 * s));
        ui.panel(px, py, pw, ph, 0.97);
        ui.text_center(w * 0.5, py + 7.0 * s, "CONTROLES", 2.2, ui::GOLD);
        let y0 = py + 10.0 * s + ui.line_h(2.2);
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = y0 + i as f32 * lh;
            if i % 2 == 0 {
                ui.rect(px + 8.0 * s, y - 2.0 * s, pw - 16.0 * s, lh, [0.25, 0.18, 0.38, 0.35]);
            }
            ui.text_sh(px + 14.0 * s + kw - ui.measure(k, 1.0), y, k, 1.0, ui::GOLD);
            ui.text_sh(px + 26.0 * s + kw, y, v, 1.0, ui::WHITE);
        }
        let mut y = y0 + rows.len() as f32 * lh + lh * 0.5;
        for l in &tip_lines {
            ui.text_center(w * 0.5, y, l, 1.0, [0.75, 0.9, 1.0, 1.0]);
            y += lh;
        }
        ui.text_center(w * 0.5, y + lh * 0.3, "H, ESC ou ESPAÇO para fechar", 1.0, ui::DIM);
    }

    fn ui_pause(&mut self, sel: usize) {
        let items = self.pause_items();
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.02, 0.55]);
        let lh = ui.line_h(1.4);
        let pw = items.iter().map(|i| ui.measure(i, 1.4)).fold(0.0, f32::max) + 30.0 * s;
        let ph = lh * items.len() as f32 + ui.line_h(2.5) + 16.0 * s;
        let (px, py) = (w * 0.5 - pw * 0.5, h * 0.5 - ph * 0.5);
        ui.panel(px, py, pw, ph, 0.95);
        ui.text_center(w * 0.5, py + 6.0 * s, "PAUSA", 2.5, ui::GOLD);
        for (i, it) in items.iter().enumerate() {
            let y = py + 10.0 * s + ui.line_h(2.5) + i as f32 * lh;
            let col = if i == sel { ui::GOLD } else { ui::WHITE };
            ui.text_sh(px + 16.0 * s, y, it, 1.4, col);
            if i == sel {
                ui.text(px + 6.0 * s, y, "▶", 1.4, ui::GOLD);
            }
        }
    }

    fn ui_clear(&mut self) {
        let id = self.level.id;
        let embers = (self.level.embers.iter().filter(|e| e.taken).count(), self.level.embers.len());
        let t = self.level_time;
        let deaths = self.deaths;
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.02, 0.35]);
        let pw = 260.0 * s;
        let ph = 130.0 * s;
        let (px, py) = (w * 0.5 - pw * 0.5, h * 0.5 - ph * 0.5);
        ui.panel(px, py, pw, ph, 0.95);
        ui.text_center(w * 0.5, py + 10.0 * s, "FASE CONCLUÍDA!", 2.5, ui::GOLD);
        let rows = [
            ("Tempo", format!("{:02}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32)),
            ("Brasas da Chama", if embers.1 > 0 { format!("✦ {}/{}", embers.0, embers.1) } else { "-".into() }),
            ("Quedas", format!("{deaths}")),
        ];
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = py + 48.0 * s + i as f32 * ui.line_h(1.4);
            ui.text_sh(px + 20.0 * s, y, k, 1.4, ui::WHITE);
            let vw = ui.measure(v, 1.4);
            ui.text_sh(px + pw - 20.0 * s - vw, y, v, 1.4, ui::GOLD);
        }
        if embers.1 > 0 && embers.0 == embers.1 {
            ui.text_center(w * 0.5, py + ph - 34.0 * s, "★ Todas as brasas! ★", 1.0, [1.0, 0.65, 0.3, 1.0]);
        }
        let next = if id + 1 < LEVEL_COUNT { "ESPAÇO: próxima fase" } else { "ESPAÇO: continuar" };
        if (self.elapsed * 2.0) as i32 % 2 == 0 {
            ui.text_center(w * 0.5, py + ph - 18.0 * s, next, 1.0, ui::DIM);
        }
    }

    fn ui_dead(&mut self) {
        let boss = self.boss.is_some();
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        ui.rect(0.0, 0.0, w, h, [0.05, 0.0, 0.04, 0.5]);
        ui.text_center(w * 0.5, h * 0.38, "SUA CHAMA VACILOU...", 3.0, [0.95, 0.45, 0.45, 1.0]);
        ui.text_center(w * 0.5, h * 0.38 + ui.line_h(3.0) + 6.0 * s, "Mas uma chama de verdade nunca se apaga.", 1.2, [0.92, 0.88, 0.85, 1.0]);
        if (self.elapsed * 2.0) as i32 % 2 == 0 {
            let msg = if boss { "ESPAÇO: recomeçar a batalha" } else { "ESPAÇO: tentar de novo do último lampião" };
            ui.text_center(w * 0.5, h * 0.62, msg, 1.0, ui::DIM);
        }
    }

    fn ui_ending(&mut self) {
        let t = self.ending_t;
        let total_embers: usize = self.save.embers.iter().sum();
        let tt = self.total_time;
        let deaths = self.total_deaths;
        let ui = &mut self.ui;
        let (w, h, s) = (ui.w, ui.h, ui.scale);
        let page_t = 6.0;
        let idx = (t / page_t) as usize;
        if idx < ENDING.len() {
            let local = t - idx as f32 * page_t;
            let a = (local.min(1.0)) * ((page_t - local).min(1.0));
            ui.rect(0.0, h * 0.62, w, ui.line_h(1.8) * 3.5, [0.0, 0.0, 0.0, 0.35 * a]);
            for (i, l) in ui.wrap(ENDING[idx], 1.8, w * 0.75).iter().enumerate() {
                ui.text_center(w * 0.5, h * 0.64 + i as f32 * ui.line_h(1.8) * 1.1, l, 1.8, ui::with_alpha([1.0, 0.96, 0.88, 1.0], a));
            }
        } else {
            let k = ((t - ENDING.len() as f32 * page_t) / 1.5).min(1.0);
            ui.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.02, 0.45 * k]);
            let lines: Vec<(String, f32, ui::Color)> = vec![
                ("A ÚLTIMA CHAMA".into(), 4.0, ui::GOLD),
                ("".into(), 1.0, ui::WHITE),
                ("Obrigado por jogar!".into(), 1.8, ui::WHITE),
                ("".into(), 1.0, ui::WHITE),
                (format!("Tempo total  {:02}:{:02}", (tt / 60.0) as u32, (tt % 60.0) as u32), 1.3, ui::WHITE),
                (format!("Brasas da Chama  ✦ {total_embers}/15"), 1.3, [1.0, 0.65, 0.3, 1.0]),
                (format!("Quedas  {deaths}"), 1.3, ui::WHITE),
                ("".into(), 1.0, ui::WHITE),
                ("Motor: OCTO-ENGINE · Rust + wgpu".into(), 1.0, ui::DIM),
                ("Arte, fases, fonte e som 100% procedurais".into(), 1.0, ui::DIM),
            ];
            let mut y = h * 0.2;
            for (l, sz, c) in &lines {
                ui.text_center(w * 0.5, y, l, *sz, ui::with_alpha(*c, k));
                y += ui.line_h(*sz) * 1.15;
            }
            if (self.elapsed * 2.0) as i32 % 2 == 0 {
                ui.text_center(w * 0.5, h - 20.0 * s, "ESPAÇO: voltar ao título", 1.0, ui::with_alpha(ui::DIM, k));
            }
        }
    }

    // ------------------------------------------------------------------ testing hooks

    /// Screenshot helper: jump straight into a phase with the given setup.
    pub fn debug_setup(&mut self, scene: &str) {
        self.skip_intro = true;
        match scene {
            "title" => self.enter_title(),
            "story" => {
                self.enter_title();
                self.screen = Screen::Story { page: 1 };
            }
            s if s.starts_with("level") => {
                let id: usize = s[5..].parse().unwrap_or(1);
                self.load_level(id.saturating_sub(1).min(LEVEL_COUNT - 1));
            }
            "dialog" => {
                self.skip_intro = false;
                self.load_level(0);
                self.card = 0.0;
            }
            s if s.starts_with("cut") => {
                // cutN: phase N intro cutscene, played from the start
                let id: usize = s[3..].parse().unwrap_or(1);
                self.skip_intro = false;
                self.apply_next(Next::Level(id.saturating_sub(1).min(LEVEL_COUNT - 1)));
                self.fade = 0.0;
                self.next = None;
                return;
            }
            "victory" => {
                self.load_level(3);
                for i in 0..3 {
                    self.level.braziers[i].lit = true;
                }
                if let Some(b) = &mut self.boss {
                    b.hp = 1;
                }
                self.hero.a.pos = self.level.braziers[3].pos + Vec3::new(0.0, 0.0, 1.0);
                self.level.braziers[3].lit = true;
                self.ignite_brazier(3);
            }
            "ascend" => {
                self.load_level(2);
                if let Some(g) = &mut self.level.gate {
                    g.open = true;
                    g.sink = 1.0;
                }
                self.portal_open = true;
                let p = self.level.portal;
                self.hero.a.pos = Vec3::new(p.x, 4.0, p.z + 0.2);
                let sc = self.ascend_script();
                self.start_cutscene(sc, false);
            }
            "help" => {
                self.load_level(1);
                self.help = true;
            }
            "pause" => {
                self.load_level(0);
                self.screen = Screen::Paused { sel: 0 };
            }
            "clear" => {
                self.load_level(1);
                self.level.embers[0].taken = true;
                self.screen = Screen::Clear;
            }
            "dead" => {
                self.load_level(1);
                self.screen = Screen::Dead;
            }
            "boss" => {
                self.load_level(3);
                self.level.braziers[0].lit = true;
                self.level.braziers[1].lit = true;
                if let Some(b) = &mut self.boss {
                    b.hp = 2;
                    b.attack = 0.3;
                }
                self.hero.a.pos = Vec3::new(17.0, 3.0, 30.0);
            }
            "puzzle" => {
                self.load_level(2);
                self.hero.a.pos = Vec3::new(28.5, 2.0, 33.0);
            }
            "ending" => {
                self.load_level(3);
                self.eclipse = 0.0;
                self.boss = None;
                self.screen = Screen::Ending;
                self.ending_t = 2.0;
            }
            _ => {}
        }
        self.fade = 0.0;
        self.next = None;
        self.camera.target = self.hero.a.pos + Vec3::Y;
    }

    /// Screenshot helper: is the game in normal play (for scripted tests)?
    pub fn hero_pos(&self) -> Vec3 {
        self.hero.a.pos
    }

    pub fn debug_state(&self) -> String {
        format!("{:?} hp={} cut={} dialog={} wisp0={:?}", self.screen, self.hero.hp, self.cutscene.is_some(), self.dialog.is_some(), self.level.wisps.iter().find(|w| w.dead <= 0.0).map(|w| w.pos))
    }
}

#[derive(Clone, Copy)]
enum Interact {
    Npc(usize),
    Lamp(usize),
    Sign(usize),
}

fn move_actor(world: &crate::world::World, a: &mut Actor, dir: Vec3, speed: f32, dt: f32) {
    a.moving = dir != Vec3::ZERO;
    if a.moving {
        let d = dir * speed * dt;
        let cur = world.height_at(a.pos.x, a.pos.z);
        if world.can_stand(a.pos.x + d.x, a.pos.z, cur, 0.3) {
            a.pos.x += d.x;
        }
        if world.can_stand(a.pos.x, a.pos.z + d.z, cur, 0.3) {
            a.pos.z += d.z;
        }
        a.face = dir;
        a.anim += dt * speed / 4.2;
    }
    let gy = world.height_at(a.pos.x, a.pos.z);
    a.pos.y += (gy - a.pos.y) * (1.0 - (-14.0 * dt).exp());
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn game_at(level: usize) -> Game {
        let mut g = Game::new(crate::texture::build_sprite_sheet());
        g.skip_intro = true;
        g.load_level(level);
        g
    }

    fn step(g: &mut Game, input: &Input, n: usize) {
        for _ in 0..n {
            g.update(DT, input, 16.0 / 9.0);
            g.prepare(640, 360);
        }
    }

    fn press(g: &mut Game, key: KeyCode) {
        let mut i = Input::default();
        i.pressed.push(key);
        i.held.insert(key);
        step(g, &i, 1);
    }

    fn hold_until(g: &mut Game, key: KeyCode, max: usize, mut done: impl FnMut(&Game) -> bool) {
        let mut i = Input::default();
        i.held.insert(key);
        for _ in 0..max {
            if done(g) {
                break;
            }
            step(g, &i, 1);
        }
        step(g, &Input::default(), 30);
    }

    /// Let a running cutscene play out, tapping Space to advance dialogue.
    fn watch(g: &mut Game) {
        for f in 0..60 * 90 {
            if g.cutscene.is_none() {
                break;
            }
            let mut i = Input::default();
            if f % 30 == 29 {
                i.pressed.push(KeyCode::Space);
            }
            step(g, &i, 1);
        }
        assert!(g.cutscene.is_none(), "cutscene never finished");
        step(g, &Input::default(), 2);
    }

    fn teleport(g: &mut Game, x: f32, z: f32) {
        let y = g.level.world.height_at(x, z);
        g.hero.a.pos = Vec3::new(x, y, z);
        g.hero.invuln = 1000.0;
    }

    #[test]
    fn town_lamps_open_the_portal() {
        let mut g = game_at(0);
        let lamps: Vec<Vec3> = g.level.lamps.iter().map(|l| l.pos).collect();
        for p in lamps {
            teleport(&mut g, p.x + 0.7, p.z + 0.5);
            press(&mut g, KeyCode::Space);
            g.dialog = None;
        }
        assert_eq!(g.lamp_count().0, g.lamp_count().1);
        step(&mut g, &Input::default(), 5);
        assert!(g.portal_open);
        assert!(g.cutscene.is_some(), "the stone circle awakening should be shown");
        watch(&mut g);
        let p = g.level.portal;
        teleport(&mut g, p.x, p.z + 0.3);
        step(&mut g, &Input::default(), 3);
        assert!(g.cutscene.is_some(), "Lio should rise in the beam of light");
        watch(&mut g);
        assert!(matches!(g.screen, Screen::Clear));
        assert!(g.save.unlocked >= 2);
    }

    #[test]
    fn forest_seeds_open_the_thorns() {
        let mut g = game_at(1);
        let seeds: Vec<Vec3> = g.level.seeds.iter().map(|s| s.pos).collect();
        // the thorns block the shrine at first
        assert!(!g.level.world.can_stand(28.5, 15.2, 2.0, 0.3) || g.level.thorns.as_ref().unwrap().open == 0.0);
        for p in seeds {
            teleport(&mut g, p.x + 0.8, p.z + 0.6);
            step(&mut g, &Input::default(), 2);
        }
        assert!(g.cutscene.is_some(), "the thorns cutscene should play");
        watch(&mut g);
        assert!(g.level.thorns.as_ref().unwrap().open >= 1.0);
        assert!(g.portal_open);
    }

    #[test]
    fn desert_puzzle_is_solvable_by_pushing() {
        let mut g = game_at(2);
        g.level.wisps.clear();
        let cell = |g: &Game, i: usize| g.level.blocks[i].cell;
        // block 1: push north onto (22,24)
        teleport(&mut g, 22.5, 28.6);
        hold_until(&mut g, KeyCode::KeyW, 900, |g| cell(g, 0) == (22, 24));
        assert_eq!(cell(&g, 0), (22, 24));
        // block 2: north to row 24, then east onto (34,24)
        teleport(&mut g, 31.5, 28.6);
        hold_until(&mut g, KeyCode::KeyW, 900, |g| cell(g, 1) == (31, 24));
        assert_eq!(cell(&g, 1), (31, 24));
        teleport(&mut g, 30.4, 24.5);
        hold_until(&mut g, KeyCode::KeyD, 900, |g| cell(g, 1) == (34, 24));
        assert_eq!(cell(&g, 1), (34, 24));
        // block 3: north until the pillar stops it, then east onto (28,29)
        teleport(&mut g, 25.5, 33.6);
        hold_until(&mut g, KeyCode::KeyW, 600, |_| false);
        assert_eq!(cell(&g, 2), (25, 29), "the pillar should stop the block");
        teleport(&mut g, 24.4, 29.5);
        hold_until(&mut g, KeyCode::KeyD, 900, |g| cell(g, 2) == (28, 29));
        assert_eq!(cell(&g, 2), (28, 29));
        step(&mut g, &Input::default(), 20);
        assert_eq!(g.plates_pressed, 3);
        watch(&mut g);
        assert!(g.level.gate.as_ref().unwrap().open);
        assert!(g.portal_open);
        // walk through the opened gate up to the temple
        teleport(&mut g, 28.5, 21.0);
        hold_until(&mut g, KeyCode::KeyW, 600, |g| g.cutscene.is_some() || matches!(g.screen, Screen::Clear));
        watch(&mut g);
        assert!(matches!(g.screen, Screen::Clear), "hero stopped at {:?}", g.hero.a.pos);
    }

    #[test]
    fn puzzle_reset_restores_blocks() {
        let mut g = game_at(2);
        g.level.wisps.clear();
        teleport(&mut g, 22.5, 28.6);
        hold_until(&mut g, KeyCode::KeyW, 900, |g| g.level.blocks[0].cell == (22, 25));
        teleport(&mut g, 40.0, 45.0);
        press(&mut g, KeyCode::KeyX);
        assert_eq!(g.level.blocks[0].cell, (22, 27));
    }

    #[test]
    fn boss_falls_to_four_braziers() {
        let mut g = game_at(3);
        let br: Vec<Vec3> = g.level.braziers.iter().map(|b| b.pos).collect();
        for p in br {
            teleport(&mut g, p.x, p.z + 1.0);
            g.hero.hp = MAX_HP;
            let mut i = Input::default();
            i.held.insert(KeyCode::Space);
            step(&mut g, &i, 90);
        }
        assert!(g.level.braziers.iter().all(|b| b.lit));
        assert!(g.boss.as_ref().unwrap().dying > 0.0);
        step(&mut g, &Input::default(), 60 * 16);
        assert!(matches!(g.screen, Screen::Ending), "victory should roll the ending");
        assert!(g.eclipse < 0.01);
    }

    #[test]
    fn wisps_hurt_and_flare_dispels() {
        let mut g = game_at(1);
        let w = g.level.wisps[0].pos;
        teleport(&mut g, w.x + 3.0, w.z);
        g.hero.invuln = 0.0;
        step(&mut g, &Input::default(), 120);
        assert!(g.hero.hp < MAX_HP, "a chasing wisp should hit the hero");
        let w = g.level.wisps[1].pos;
        teleport(&mut g, w.x + 1.5, w.z);
        g.hero.flare_cd = 0.0;
        press(&mut g, KeyCode::KeyF);
        assert!(g.level.wisps[1].dead > 0.0);
    }

    #[test]
    fn respawn_at_lamp_is_free_to_move() {
        for li in 0..4 {
            let mut g = game_at(1);
            g.level.wisps.clear();
            let p = g.level.lamps[li].pos;
            teleport(&mut g, p.x + 0.7, p.z + 0.5);
            press(&mut g, KeyCode::Space);
            assert!(g.level.lamps[li].lit);
            g.screen = Screen::Dead;
            g.respawn();
            let start = g.hero.a.pos;
            assert!(g.level.world.can_stand(start.x, start.z, start.y, 0.3), "respawn inside geometry at {start:?}");
            let mut moved = 0.0f32;
            for key in [KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD] {
                let before = g.hero.a.pos;
                let mut i = Input::default();
                i.held.insert(key);
                step(&mut g, &i, 20);
                moved = moved.max((g.hero.a.pos - before).length());
            }
            assert!(moved > 0.5, "hero stuck after respawning at lamp {li} ({start:?})");
        }
    }

    #[test]
    fn help_and_minimap_keys() {
        let mut g = game_at(1);
        let before = g.hero.a.pos;
        press(&mut g, KeyCode::KeyH);
        assert!(g.help);
        let mut i = Input::default();
        i.held.insert(KeyCode::KeyW);
        step(&mut g, &i, 30);
        assert_eq!(g.hero.a.pos, before, "the game is frozen while the help is open");
        press(&mut g, KeyCode::KeyH);
        assert!(!g.help);
        assert!(g.minimap);
        press(&mut g, KeyCode::KeyN);
        assert!(!g.minimap);
        assert!(!g.map_colors.is_empty());
    }

    #[test]
    fn every_intro_cutscene_plays_and_returns_control() {
        for id in 0..LEVEL_COUNT {
            let mut g = Game::new(crate::texture::build_sprite_sheet());
            g.apply_next(Next::Level(id));
            assert!(g.cutscene.is_some(), "phase {id} has an intro");
            watch(&mut g);
            assert_eq!(g.screen, Screen::Playing);
            assert!(g.card > 0.0, "phase title appears when control returns");
            assert!(g.hero.lift <= 0.0, "hero landed");
            if let Some(b) = &g.boss {
                assert!(b.rise >= 1.0, "the boss emerged");
            }
            if id == 0 {
                assert!(g.level.lamps.iter().all(|l| !l.lit));
                let odila = g.level.npcs[0].actor.pos;
                assert!((odila - g.level.spawn).length() < 1.6, "Odila walked up to Lio");
            }
            // the player can move afterwards
            let before = g.hero.a.pos;
            let mut i = Input::default();
            i.held.insert(KeyCode::KeyW);
            step(&mut g, &i, 30);
            assert!((g.hero.a.pos - before).length() > 0.5, "phase {id}: no control after the intro");
        }
    }

    #[test]
    fn skipping_the_boss_intro_still_raises_the_boss() {
        let mut g = Game::new(crate::texture::build_sprite_sheet());
        g.apply_next(Next::Level(3));
        step(&mut g, &Input::default(), 10);
        press(&mut g, KeyCode::Escape);
        assert!(g.cutscene.is_none());
        assert!(g.boss.as_ref().unwrap().rise >= 1.0);
        assert!(g.hero.lift <= 0.0);
    }

    #[test]
    fn menus_navigate() {
        let mut g = Game::new(crate::texture::build_sprite_sheet());
        step(&mut g, &Input::default(), 60);
        press(&mut g, KeyCode::Space); // new game -> story
        step(&mut g, &Input::default(), 60);
        assert!(matches!(g.screen, Screen::Story { .. }));
        for _ in 0..STORY.len() {
            press(&mut g, KeyCode::Space);
            step(&mut g, &Input::default(), 5);
        }
        step(&mut g, &Input::default(), 90);
        assert!(matches!(g.screen, Screen::Playing));
        assert_eq!(g.level.id, 0);
        assert!(g.cutscene.is_some(), "the prologue cutscene should start");
        press(&mut g, KeyCode::Escape); // skips the cutscene
        assert!(g.cutscene.is_none());
        assert!(g.level.lamps.iter().all(|l| !l.lit), "skipping still puts the lamps out");
        assert_eq!(g.screen, Screen::Playing);
        press(&mut g, KeyCode::Escape);
        assert!(matches!(g.screen, Screen::Paused { .. }));
        press(&mut g, KeyCode::Escape);
        assert!(matches!(g.screen, Screen::Playing));
    }
}
