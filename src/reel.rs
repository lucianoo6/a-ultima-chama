//! Gameplay trailer director: a scripted "player" that plays through highlights of
//! every phase (walking, lighting lamps, flaring wisps, pushing blocks, the boss)
//! so `--reel` can record a video entirely inside the engine.

use super::{Game, Next, Screen};
use crate::input::Input;
use crate::levels::LEVEL_COUNT;
use glam::Vec3;
use winit::keyboard::KeyCode;

/// One shot of the trailer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shot {
    Title,
    Prologue,
    TownLamp,
    ForestWisp,
    ForestSeed,
    DesertPush,
    DesertGate,
    BossRise,
    BossFight,
    Victory,
    EndCard,
}

pub const SHOTS: &[(Shot, f32)] = &[
    (Shot::Title, 4.5),
    (Shot::Prologue, 9.5),
    (Shot::TownLamp, 7.5),
    (Shot::ForestWisp, 7.5),
    (Shot::ForestSeed, 4.5),
    (Shot::DesertPush, 6.0),
    (Shot::DesertGate, 6.5),
    (Shot::BossRise, 10.0),
    (Shot::BossFight, 8.5),
    (Shot::Victory, 14.0),
    (Shot::EndCard, 5.5),
];

pub struct Director {
    pub shot: Shot,
    pub t: f32,
    flags: u32,
    wp: usize,
}

impl Director {
    pub fn new(shot: Shot) -> Self {
        Self { shot, t: 0.0, flags: 0, wp: 0 }
    }
    /// Fire once when the shot clock passes `at`.
    fn once(&mut self, bit: u32, at: f32) -> bool {
        if self.t >= at && self.flags & (1 << bit) == 0 {
            self.flags |= 1 << bit;
            true
        } else {
            false
        }
    }
}

impl Game {
    /// Keys that walk the hero toward `target` given the current camera.
    fn steer(&self, target: Vec3, input: &mut Input) -> bool {
        self.steer_tol(target, 0.3, input)
    }

    fn steer_tol(&self, target: Vec3, tol: f32, input: &mut Input) -> bool {
        let d = Vec3::new(target.x - self.hero.a.pos.x, 0.0, target.z - self.hero.a.pos.z);
        let len = d.length();
        if len < tol {
            return true;
        }
        let (f, r) = (d.dot(self.camera.forward_xz()) / len, d.dot(self.camera.right_xz()) / len);
        if f > 0.25 {
            input.held.insert(KeyCode::KeyW);
        }
        if f < -0.25 {
            input.held.insert(KeyCode::KeyS);
        }
        if r > 0.25 {
            input.held.insert(KeyCode::KeyD);
        }
        if r < -0.25 {
            input.held.insert(KeyCode::KeyA);
        }
        false
    }

    fn place(&mut self, x: f32, z: f32) {
        let y = self.level.world.height_at(x, z);
        self.hero.a.pos = Vec3::new(x, y, z);
        self.checkpoint = self.hero.a.pos;
        self.camera.target = self.hero.a.pos + Vec3::Y;
    }

    pub fn reel_setup(&mut self, shot: Shot) {
        self.caption = None;
        self.reel_endcard = false;
        self.reel_opener = false;
        self.skip_intro = true;
        self.help = false;
        match shot {
            Shot::Title | Shot::EndCard => {
                self.enter_title();
                self.reel_endcard = true;
                self.reel_opener = shot == Shot::Title;
                if shot == Shot::EndCard {
                    self.time_of_day = 7.4;
                    self.camera.yaw = 0.8;
                }
            }
            Shot::Prologue => {
                self.skip_intro = false;
                self.apply_next(Next::Level(0));
            }
            Shot::TownLamp => {
                self.load_level(0);
                self.time_of_day = 19.4;
                self.place(26.5, 36.6);
                self.caption = Some("Acenda os lampiões".into());
            }
            Shot::ForestWisp => {
                self.load_level(1);
                self.place(24.0, 40.5);
                self.caption = Some("Dissipe as sombras com o clarão".into());
                // keep only the wisp guarding the bridge nearby
                for (i, w) in self.level.wisps.iter_mut().enumerate() {
                    if i != 8 {
                        w.dead = 999.0;
                    } else {
                        w.pos = Vec3::new(23.0, 2.35, 34.0);
                    }
                }
            }
            Shot::ForestSeed => {
                self.load_level(1);
                self.place(15.5, 37.6);
                for w in &mut self.level.wisps {
                    w.dead = 999.0;
                }
                self.caption = Some("Recupere as Sementes de Luz".into());
            }
            Shot::DesertPush => {
                self.load_level(2);
                self.level.wisps.clear();
                self.place(22.5, 29.2);
                self.caption = Some("Empurre as pedras até as placas".into());
            }
            Shot::DesertGate => {
                self.load_level(2);
                self.level.wisps.clear();
                self.level.blocks[0].cell = (22, 24);
                self.level.blocks[1].cell = (34, 24);
                self.level.blocks[2].cell = (26, 29);
                for b in &mut self.level.blocks {
                    b.from = (b.cell.0 as f32, b.cell.1 as f32);
                }
                self.place(25.3, 29.5);
                self.caption = None;
            }
            Shot::BossRise => {
                self.skip_intro = false;
                self.apply_next(Next::Level(LEVEL_COUNT - 1));
            }
            Shot::BossFight => {
                self.debug_setup("boss");
                self.place(18.2, 29.0);
                if let Some(b) = &mut self.boss {
                    b.attack = 1.0;
                }
                self.caption = Some("Enfrente o Devorador de Sóis".into());
            }
            Shot::Victory => {
                self.debug_setup("victory");
            }
        }
        self.screen = if matches!(shot, Shot::Title | Shot::EndCard) { self.screen } else { Screen::Playing };
        self.fade = 0.7;
        self.next = None;
    }

    /// Input of the scripted player for this instant of the shot.
    pub fn reel_input(&mut self, d: &mut Director) -> Input {
        let mut i = Input::default();
        let t = d.t;
        // dialogue during cutscenes advances on its own
        let tap = |i: &mut Input| i.pressed.push(KeyCode::Space);
        match d.shot {
            Shot::Title | Shot::EndCard => {}
            Shot::Prologue => {}
            Shot::TownLamp => {
                let lamp = Vec3::new(24.3, 2.0, 32.5);
                if t < 3.6 {
                    self.steer(lamp + Vec3::new(0.7, 0.0, 0.6), &mut i);
                } else if d.once(0, 3.7) {
                    tap(&mut i);
                } else if t > 4.6 {
                    i.held.insert(KeyCode::ShiftLeft);
                    self.steer(Vec3::new(22.0, 2.0, 27.2), &mut i);
                }
            }
            Shot::ForestWisp => {
                let w = self.level.wisps[8].pos;
                let near = (w - self.hero.a.pos).length() < 2.6 && self.level.wisps[8].dead <= 0.0;
                if near && self.hero.flare_cd <= 0.0 {
                    i.pressed.push(KeyCode::KeyF);
                    i.held.insert(KeyCode::KeyF);
                }
                if t > 0.6 {
                    // follow the trail: around the bend, wait for the wisp, then on to the bridge
                    let route = [Vec3::new(23.1, 2.0, 38.9), Vec3::new(22.9, 2.0, 37.0), Vec3::new(23.3, 2.0, 34.5), Vec3::new(24.0, 2.0, 30.5)];
                    let limit = if t < 2.8 { 1 } else { route.len() - 1 };
                    let p = route[d.wp];
                    if Vec3::new(p.x - self.hero.a.pos.x, 0.0, p.z - self.hero.a.pos.z).length() < 0.45 && d.wp < limit {
                        d.wp += 1;
                    }
                    self.steer(route[d.wp], &mut i);
                }
            }
            Shot::ForestSeed => {
                if t > 0.5 {
                    self.steer_tol(Vec3::new(12.8, 2.0, 35.8), 0.08, &mut i);
                }
            }
            Shot::DesertPush => {
                if t > 0.6 && self.level.blocks[0].cell != (22, 24) {
                    i.held.insert(KeyCode::KeyW);
                }
            }
            Shot::DesertGate => {
                if self.cutscene.is_none() && t < 2.5 {
                    i.held.insert(KeyCode::KeyD);
                }
            }
            Shot::BossRise => {
                if d.once(0, 3.3) {
                    tap(&mut i);
                }
            }
            Shot::BossFight => {
                let br = self.level.braziers[2].pos + Vec3::new(0.3, 0.0, 1.1);
                if t > 0.3 && !self.level.braziers[2].lit {
                    let arrived = self.steer(br, &mut i);
                    i.held.insert(KeyCode::ShiftLeft);
                    if arrived || (self.level.braziers[2].pos - self.hero.a.pos).length() < 1.6 {
                        i.held.clear();
                        i.held.insert(KeyCode::Space);
                    }
                }
                if self.level.braziers[2].lit && t > 0.3 {
                    i.held.insert(KeyCode::ShiftLeft);
                    self.steer(Vec3::new(27.5, 3.0, 15.8), &mut i);
                }
                // flare away anything that gets too close
                let hp = self.hero.a.pos;
                let threat = self.level.wisps.iter().any(|w| w.dead <= 0.0 && (w.pos - hp).length() < 3.2) || self.orbs.iter().any(|o| (o.pos - hp).length() < 2.5);
                if threat && self.hero.flare_cd <= 0.0 {
                    i.pressed.push(KeyCode::KeyF);
                }
            }
            Shot::Victory => {
                for (bit, at) in [(0u32, 2.2f32), (1, 6.8)] {
                    if d.once(bit, at) {
                        tap(&mut i);
                    }
                }
            }
        }
        i
    }
}
