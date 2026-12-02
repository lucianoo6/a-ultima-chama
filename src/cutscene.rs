//! In-engine cutscenes: scripted camera moves, characters walking, world events
//! and dialogue, framed by cinema bars. A script is a list of `Step`s run in order;
//! camera moves and walks run in the background so they can overlap other steps.
//! ESC skips the rest, applying every remaining world event so the state stays consistent.

use super::{confirm, Game, Next, Screen};
use crate::audio_events::{Music, Sfx};
use crate::particles::Particle;
use glam::Vec3;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy)]
pub enum Focus {
    Hero,
    Point(Vec3),
    Boss,
}

#[derive(Clone)]
pub enum Step {
    /// Move the camera to look at `focus` (yaw is relative to the yaw before the cutscene).
    Cam { focus: Focus, yaw: f32, pitch: f32, dist: f32, dur: f32, wait: bool },
    /// Glide back to the normal gameplay camera.
    CamBack { dur: f32 },
    Wait(f32),
    Say(&'static str, &'static str),
    /// NPC `i` walks to a point (in the background).
    Walk(usize, Vec3),
    Do(Ev),
    Until(Cond),
}

#[derive(Clone, Copy)]
pub enum Ev {
    LampsAllOn,
    LampOut(usize),
    Shake(f32),
    Flash([f32; 4]),
    Sfx(Sfx),
    Music(Music),
    /// Hero rises (+1) into a beam of light or descends (-1) out of one.
    HeroLift(f32),
    HeroFace(Vec3),
    BossRise,
    /// Leave the phase: results screen.
    Clear,
    GoEnding,
}

#[derive(Clone, Copy)]
pub enum Cond {
    ThornsOpen,
    GateOpen,
    BossRisen,
    HeroLanded,
}

#[derive(Clone, Copy)]
pub struct CamPose {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

pub struct CamTween {
    from: CamPose,
    to: CamPose,
    t: f32,
    dur: f32,
}

pub struct Cutscene {
    steps: Vec<Step>,
    idx: usize,
    step_t: f32,
    started: bool,
    base: CamPose,
    walkers: Vec<(usize, Vec3)>,
    /// show the phase title card when the cutscene ends
    pub card_after: bool,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Game {
    pub(super) fn cam_pose(&self) -> CamPose {
        CamPose { target: self.camera.target, yaw: self.camera.yaw, pitch: self.camera.pitch, dist: self.camera.distance }
    }

    fn gameplay_pose(&self, base: CamPose) -> CamPose {
        CamPose { target: self.hero.a.pos + Vec3::Y, yaw: base.yaw, pitch: self.level.cam_pitch, dist: self.level.cam_dist }
    }

    pub(super) fn start_cutscene(&mut self, steps: Vec<Step>, card_after: bool) {
        // a cutscene that starts while another runs keeps the original "home" camera
        let base = self.cutscene.as_ref().map_or_else(|| self.cam_pose(), |c| c.base);
        self.cutscene = Some(Cutscene { steps, idx: 0, step_t: 0.0, started: false, base, walkers: Vec::new(), card_after });
        self.dialog = None;
        self.hero.a.moving = false;
    }

    fn focus_point(&self, f: Focus) -> Vec3 {
        match f {
            Focus::Hero => self.hero.a.pos + Vec3::Y,
            Focus::Point(p) => p,
            Focus::Boss => self.boss.as_ref().map_or(self.level.center, |b| b.home + Vec3::Y * 3.0),
        }
    }

    pub(super) fn apply_ev(&mut self, ev: Ev, quiet: bool) {
        match ev {
            Ev::LampsAllOn => {
                for l in &mut self.level.lamps {
                    l.lit = true;
                    l.lit_t = 10.0;
                }
            }
            Ev::LampOut(i) => {
                if let Some(l) = self.level.lamps.get_mut(i) {
                    l.lit = false;
                    let p = l.pos + Vec3::Y * 2.5;
                    if !quiet {
                        self.sfx.push(Sfx::Wind);
                        for _ in 0..14 {
                            let v = Vec3::new(self.rng.range(-0.4, 0.4), self.rng.range(0.6, 1.4), self.rng.range(-0.4, 0.4));
                            self.particles.spawn(Particle {
                                pos: p, vel: v, life: 1.8, max_life: 1.8, size0: 0.25, size1: 1.1, color0: [0.3, 0.28, 0.35, 0.6], color1: [0.2, 0.2, 0.25, 0.0],
                                square: false, additive: 0.0, intensity: 1.0, drag: 0.6, gravity: 0.0, sway: 0.6,
                            });
                        }
                    }
                }
            }
            Ev::Shake(a) => {
                if !quiet {
                    self.shake = self.shake.max(a);
                }
            }
            Ev::Flash(c) => {
                if !quiet {
                    self.flash = c;
                }
            }
            Ev::Sfx(s) => {
                if !quiet {
                    self.sfx.push(s);
                }
            }
            Ev::Music(m) => self.music = m,
            Ev::HeroLift(dir) => {
                self.hero.lift_dir = dir;
                if dir < 0.0 {
                    self.hero.lift = if quiet { 0.0 } else { 1.0 };
                }
            }
            Ev::HeroFace(d) => self.hero.a.face = d,
            Ev::BossRise => {
                if let Some(b) = &mut self.boss {
                    if quiet {
                        b.rise = 1.0;
                    } else {
                        b.rise = b.rise.max(0.0001);
                    }
                }
            }
            Ev::Clear => {
                self.level_cleared();
                self.screen = Screen::Clear;
                self.hero.lift = 0.0;
                self.hero.lift_dir = 0.0;
                self.cutscene = None;
                self.dialog = None;
            }
            Ev::GoEnding => {
                self.level_cleared();
                self.go(Next::Ending);
            }
        }
    }

    fn cond_done(&self, c: Cond) -> bool {
        match c {
            Cond::ThornsOpen => self.level.thorns.as_ref().map_or(true, |t| t.open >= 1.0),
            Cond::GateOpen => self.level.gate.as_ref().map_or(true, |g| g.sink >= 1.0),
            Cond::BossRisen => self.boss.as_ref().map_or(true, |b| b.rise >= 1.0),
            Cond::HeroLanded => self.hero.lift <= 0.0,
        }
    }

    /// Dialogue typing / advancing. Returns while a dialogue is open.
    pub(super) fn tick_dialog(&mut self, dt: f32, input: &crate::input::Input) {
        if let Some(d) = &mut self.dialog {
            let before = d.shown as usize;
            d.shown += dt * 55.0;
            let len = d.lines.front().map_or(0, |l| l.1.chars().count());
            if (d.shown as usize) / 3 != before / 3 && (d.shown as usize) < len {
                self.sfx.push(Sfx::Blip);
            }
            if confirm(input) || input.was_pressed(KeyCode::KeyF) {
                if (d.shown as usize) < len {
                    d.shown = len as f32;
                } else {
                    d.lines.pop_front();
                    d.shown = 0.0;
                    self.sfx.push(Sfx::Select);
                }
            }
            if d.lines.is_empty() {
                self.dialog = None;
            }
        }
    }

    /// Background animations shared by cutscenes and play (camera tween, lifts, boss rising).
    fn tick_cinematics(&mut self, dt: f32) {
        if let Some(tw) = &mut self.cam_tween {
            tw.t += dt;
            let k = ease(tw.t / tw.dur.max(0.001));
            let (a, b) = (tw.from, tw.to);
            self.camera.target = a.target.lerp(b.target, k);
            self.camera.yaw = a.yaw + (b.yaw - a.yaw) * k;
            self.camera.pitch = a.pitch + (b.pitch - a.pitch) * k;
            self.camera.distance = a.dist + (b.dist - a.dist) * k;
            if tw.t >= tw.dur {
                self.cam_tween = None;
            }
        }
        // hero carried by a beam of light
        if self.hero.lift_dir != 0.0 {
            self.hero.lift = (self.hero.lift + self.hero.lift_dir * dt / 1.6).clamp(0.0, 1.0);
            if self.hero.lift <= 0.0 && self.hero.lift_dir < 0.0 {
                self.hero.lift_dir = 0.0;
                self.dust_burst(self.hero.a.pos + Vec3::Y * 0.1, 12, [1.0, 0.9, 0.7]);
            }
            let p = self.hero.a.pos;
            for _ in 0..3 {
                if self.rng.chance(dt * 30.0) {
                    let a = self.rng.range(0.0, 6.28);
                    let r = self.rng.range(0.1, 0.8);
                    self.particles.spawn(Particle {
                        pos: p + Vec3::new(a.cos() * r, self.rng.range(0.0, 3.0), a.sin() * r), vel: Vec3::new(0.0, self.rng.range(2.0, 4.0), 0.0), life: 1.2, max_life: 1.2, size0: 0.14, size1: 0.03,
                        color0: [1.0, 0.92, 0.6, 1.0], color1: [1.0, 0.6, 0.2, 0.0], square: true, additive: 1.0, intensity: 6.0, drag: 0.0, gravity: 0.0, sway: 0.2,
                    });
                }
            }
        }
        // the Devourer emerging from the dais
        if let Some(b) = &mut self.boss {
            if b.rise > 0.0 && b.rise < 1.0 {
                b.rise = (b.rise + dt / 2.8).min(1.0);
                self.shake = self.shake.max(0.25);
                let home = b.home;
                if self.rng.chance(dt * 50.0) {
                    let a = self.rng.range(0.0, 6.28);
                    self.particles.spawn(Particle {
                        pos: home + Vec3::new(a.cos() * 2.2, 0.2, a.sin() * 2.2), vel: Vec3::new(0.0, self.rng.range(2.0, 5.0), 0.0), life: 1.4, max_life: 1.4, size0: 0.5, size1: 0.1,
                        color0: [0.15, 0.06, 0.3, 0.9], color1: [0.7, 0.4, 1.0, 0.0], square: true, additive: 0.4, intensity: 2.5, drag: 0.5, gravity: 0.0, sway: 0.3,
                    });
                }
            }
        }
    }

    /// Runs every frame of normal play too, so lifts/tweens finish after a cutscene.
    pub(super) fn tick_background(&mut self, dt: f32) {
        self.tick_cinematics(dt);
    }

    pub(super) fn update_cutscene(&mut self, dt: f32, input: &crate::input::Input) {
        self.animate_world(dt);
        if self.boss.as_ref().map_or(false, |b| b.dying > 0.0) {
            self.update_boss(dt);
        }
        // walkers
        let walkers = self.cutscene.as_ref().map(|c| c.walkers.clone()).unwrap_or_default();
        let mut arrived = Vec::new();
        for (i, to) in walkers {
            if let Some(n) = self.level.npcs.get_mut(i) {
                let d = Vec3::new(to.x - n.actor.pos.x, 0.0, to.z - n.actor.pos.z);
                if d.length() < 0.1 {
                    n.actor.moving = false;
                    arrived.push(i);
                } else {
                    let dir = d.normalize();
                    n.actor.pos += dir * (1.9 * dt).min(d.length());
                    n.actor.face = dir;
                    n.actor.moving = true;
                    n.actor.anim += dt * 1.9 / 4.2;
                }
            }
        }
        if let Some(c) = &mut self.cutscene {
            c.walkers.retain(|w| !arrived.contains(&w.0));
        }
        if input.was_pressed(KeyCode::Escape) {
            self.skip_cutscene();
            return;
        }
        // run steps until one blocks
        loop {
            let Some(c) = &self.cutscene else { return };
            if c.idx >= c.steps.len() {
                self.end_cutscene();
                return;
            }
            let step = c.steps[c.idx].clone();
            let started = c.started;
            let mut done = true;
            match step {
                Step::Cam { focus, yaw, pitch, dist, dur, wait } => {
                    if !started {
                        let base = c.base;
                        let to = CamPose { target: self.focus_point(focus), yaw: base.yaw + yaw, pitch: pitch.to_radians(), dist };
                        self.cam_tween = Some(CamTween { from: self.cam_pose(), to, t: 0.0, dur });
                    }
                    done = !wait || self.cam_tween.is_none();
                }
                Step::CamBack { dur } => {
                    if !started {
                        let to = self.gameplay_pose(c.base);
                        self.cam_tween = Some(CamTween { from: self.cam_pose(), to, t: 0.0, dur });
                    }
                    done = self.cam_tween.is_none();
                }
                Step::Wait(d) => done = c.step_t + dt >= d,
                Step::Say(who, text) => {
                    if !started {
                        self.dialog = Some(super::Dialog { lines: [(who.to_string(), text.to_string())].into_iter().collect(), shown: 0.0 });
                        done = false;
                    } else {
                        self.tick_dialog(dt, input);
                        done = self.dialog.is_none();
                    }
                }
                Step::Walk(i, to) => {
                    if let Some(c) = &mut self.cutscene {
                        c.walkers.push((i, to));
                    }
                }
                Step::Do(ev) => self.apply_ev(ev, false),
                Step::Until(cond) => done = self.cond_done(cond),
            }
            let Some(c) = &mut self.cutscene else { return };
            if done {
                c.idx += 1;
                c.step_t = 0.0;
                c.started = false;
                // instant steps chain within the same frame
                if matches!(step, Step::Do(_) | Step::Walk(..)) || (matches!(step, Step::Cam { wait: false, .. })) {
                    continue;
                }
                return;
            } else {
                c.started = true;
                c.step_t += dt;
                return;
            }
        }
    }

    fn end_cutscene(&mut self) {
        if let Some(c) = self.cutscene.take() {
            if self.cam_tween.is_none() {
                let to = self.gameplay_pose(c.base);
                self.cam_tween = Some(CamTween { from: self.cam_pose(), to, t: 0.0, dur: 0.8 });
            }
            if c.card_after {
                self.card = 3.6;
            }
        }
        self.dialog = None;
    }

    /// ESC: jump to the end, applying every remaining world change.
    pub(super) fn skip_cutscene(&mut self) {
        let Some(c) = self.cutscene.take() else { return };
        self.dialog = None;
        for (i, to) in &c.walkers {
            if let Some(n) = self.level.npcs.get_mut(*i) {
                n.actor.pos = *to;
                n.actor.moving = false;
            }
        }
        for step in c.steps[c.idx.min(c.steps.len())..].iter() {
            match step {
                Step::Do(ev) => self.apply_ev(*ev, true),
                Step::Walk(i, to) => {
                    if let Some(n) = self.level.npcs.get_mut(*i) {
                        n.actor.pos = *to;
                        n.actor.moving = false;
                    }
                }
                _ => {}
            }
        }
        if let Some(b) = &mut self.boss {
            if b.rise > 0.0 {
                b.rise = 1.0;
            }
        }
        if let Some(t) = &mut self.level.thorns {
            if t.open > 0.0 {
                t.open = 1.0;
            }
        }
        if let Some(g) = &mut self.level.gate {
            if g.open {
                g.sink = 1.0;
            }
        }
        if self.hero.lift_dir < 0.0 {
            self.hero.lift = 0.0;
            self.hero.lift_dir = 0.0;
        }
        if matches!(self.screen, Screen::Playing) {
            let to = self.gameplay_pose(c.base);
            self.cam_tween = None;
            self.camera.target = to.target;
            self.camera.yaw = to.yaw;
            self.camera.pitch = to.pitch;
            self.camera.distance = to.dist;
            if c.card_after {
                self.card = 3.6;
            }
        }
        self.sfx.push(Sfx::Select);
    }

    // ------------------------------------------------------------------ scripts

    /// Played when a phase starts from the campaign.
    pub(super) fn intro_script(&mut self) -> Vec<Step> {
        use Step::*;
        let lv = &self.level;
        let hero = Focus::Hero;
        let intro: Vec<Step> = lv.intro.iter().map(|(w, t)| Say(w, t)).collect();
        let mut s = Vec::new();
        match lv.id {
            0 => {
                // the lamps of Sunshade die one by one
                let n = lv.lamps.len();
                s.push(Do(Ev::LampsAllOn));
                s.push(Cam { focus: Focus::Point(Vec3::new(26.0, 2.0, 24.0)), yaw: -0.5, pitch: 42.0, dist: 54.0, dur: 0.01, wait: true });
                s.push(Cam { focus: Focus::Point(Vec3::new(27.0, 2.5, 27.0)), yaw: 0.35, pitch: 36.0, dist: 44.0, dur: 7.5, wait: false });
                s.push(Wait(1.6));
                s.push(Do(Ev::Sfx(Sfx::Wind)));
                s.push(Wait(0.6));
                for i in 0..n {
                    s.push(Do(Ev::LampOut(i)));
                    s.push(Wait(0.32));
                }
                s.push(Do(Ev::Shake(0.4)));
                s.push(Wait(1.0));
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 30.0, dist: 20.0, dur: 2.2, wait: true });
                s.push(Do(Ev::HeroFace(-Vec3::Z)));
                s.push(Say("Lio", "Os lampiões... todos de uma vez?!"));
                let to = lv.spawn + Vec3::new(0.0, 0.0, -1.3);
                s.push(Walk(0, to));
                s.push(Wait(0.5));
                s.push(Say("Mestra Odila", "Lio! Que bom que a sua lanterna ainda queima."));
                s.push(Say("Mestra Odila", "Os lampiões da Chama se apagaram ao mesmo tempo. Isso não é acaso: o Eclipse está despertando."));
                s.push(Say("Mestra Odila", "Acenda os nove lampiões da vila. Quando todos brilharem, o Círculo do Amanhecer vai se abrir no alto do morro."));
                s.push(Say("Lio", "Pode deixar, Mestra. Nenhuma sombra vai tomar Sunshade!"));
                s.push(CamBack { dur: 1.6 });
            }
            1 => {
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 30.0, dist: 18.0, dur: 0.01, wait: true });
                s.push(Do(Ev::HeroLift(-1.0)));
                s.push(Do(Ev::Sfx(Sfx::Portal)));
                s.push(Until(Cond::HeroLanded));
                s.push(Wait(0.4));
                s.push(Say(intro[0].say_who(), intro[0].say_text()));
                // something moves among the trees...
                s.push(Cam { focus: Focus::Point(Vec3::new(23.5, 2.5, 34.0)), yaw: 0.0, pitch: 32.0, dist: 22.0, dur: 2.4, wait: true });
                s.push(Do(Ev::Sfx(Sfx::Orb)));
                s.push(Wait(1.2));
                s.push(Say("Lio", "Uma sombra... ela está vigiando o caminho."));
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 32.0, dist: 24.0, dur: 2.0, wait: true });
                s.extend(intro.into_iter().skip(1));
                s.push(CamBack { dur: 1.4 });
            }
            2 => {
                s.push(Do(Ev::HeroLift(1.0)));
                s.push(Cam { focus: Focus::Point(Vec3::new(28.0, 6.0, 10.0)), yaw: 0.0, pitch: 24.0, dist: 26.0, dur: 0.01, wait: true });
                s.push(Wait(1.2));
                s.push(Cam { focus: Focus::Point(Vec3::new(28.0, 2.0, 27.0)), yaw: 0.0, pitch: 40.0, dist: 34.0, dur: 4.0, wait: true });
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 32.0, dist: 20.0, dur: 2.2, wait: true });
                s.push(Do(Ev::HeroLift(-1.0)));
                s.push(Do(Ev::Sfx(Sfx::Portal)));
                s.push(Until(Cond::HeroLanded));
                s.extend(intro);
                s.push(CamBack { dur: 1.4 });
            }
            _ => {
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 30.0, dist: 20.0, dur: 0.01, wait: true });
                s.push(Do(Ev::HeroLift(-1.0)));
                s.push(Do(Ev::Sfx(Sfx::Portal)));
                s.push(Until(Cond::HeroLanded));
                s.push(Say(intro[0].say_who(), intro[0].say_text()));
                s.push(Do(Ev::Music(Music::Silence)));
                s.push(Cam { focus: Focus::Boss, yaw: 0.0, pitch: 20.0, dist: 30.0, dur: 2.6, wait: true });
                s.push(Do(Ev::BossRise));
                s.push(Do(Ev::Sfx(Sfx::BossRoar)));
                s.push(Do(Ev::Flash([0.5, 0.2, 0.9, 0.5])));
                s.push(Until(Cond::BossRisen));
                s.push(Do(Ev::Music(Music::Boss)));
                s.push(Do(Ev::Shake(0.8)));
                s.push(Say(intro[1].say_who(), intro[1].say_text()));
                s.push(Say("Lio", "Esta fagulha é a última chama de Sunshade. E ela não vai se apagar!"));
                s.push(Cam { focus: hero, yaw: 0.0, pitch: 34.0, dist: 30.0, dur: 2.0, wait: true });
                s.extend(intro.into_iter().skip(2));
                s.push(CamBack { dur: 1.2 });
            }
        }
        s
    }

    /// Lio is carried away by the beam of light: phase complete.
    pub(super) fn ascend_script(&self) -> Vec<Step> {
        use Step::*;
        vec![
            Cam { focus: Focus::Hero, yaw: 0.0, pitch: 26.0, dist: 16.0, dur: 1.2, wait: false },
            Do(Ev::Sfx(Sfx::Portal)),
            Do(Ev::HeroFace(Vec3::Z)),
            Do(Ev::HeroLift(1.0)),
            Wait(1.9),
            Do(Ev::Sfx(Sfx::Victory)),
            Do(Ev::Flash([1.0, 0.95, 0.8, 1.0])),
            Do(Ev::Clear),
        ]
    }

    pub(super) fn circle_script(&self) -> Vec<Step> {
        use Step::*;
        vec![
            Cam { focus: Focus::Point(self.level.portal + Vec3::Y), yaw: 0.0, pitch: 34.0, dist: 26.0, dur: 2.2, wait: true },
            Do(Ev::Sfx(Sfx::Portal)),
            Do(Ev::Shake(0.3)),
            Wait(1.8),
            Say("Mestra Odila", "(A voz dela ecoa da lanterna) Muito bem, Lio! O Círculo do Amanhecer despertou."),
            Say("Mestra Odila", "Suba as escadas ao norte e pise no centro do círculo."),
            CamBack { dur: 1.6 },
        ]
    }

    pub(super) fn thorns_script(&self) -> Vec<Step> {
        use Step::*;
        let b = self.level.thorns.as_ref().map(|t| t.blocker).unwrap_or([28.0, 15.0, 29.0, 16.0]);
        vec![
            Cam { focus: Focus::Point(Vec3::new((b[0] + b[2]) * 0.5, 2.5, (b[1] + b[3]) * 0.5)), yaw: 0.0, pitch: 32.0, dist: 22.0, dur: 2.0, wait: true },
            Until(Cond::ThornsOpen),
            Wait(0.6),
            Say("Lio", "As sementes afastaram os espinhos! O santuário está logo ali."),
            CamBack { dur: 1.6 },
        ]
    }

    pub(super) fn gate_script(&self) -> Vec<Step> {
        use Step::*;
        vec![
            Cam { focus: Focus::Point(Vec3::new(28.5, 3.0, 18.0)), yaw: 0.0, pitch: 30.0, dist: 24.0, dur: 1.6, wait: true },
            Until(Cond::GateOpen),
            Wait(0.5),
            Say("Mestra Odila", "O Templo do Sol despertou! Entre, Lio. O cume está perto."),
            CamBack { dur: 1.6 },
        ]
    }

    pub(super) fn victory_script(&self) -> Vec<Step> {
        use Step::*;
        vec![
            Cam { focus: Focus::Boss, yaw: 0.0, pitch: 22.0, dist: 26.0, dur: 1.6, wait: true },
            Say("Devorador de Sóis", "NÃO... A LUZ... ELA QUEIMA..."),
            Wait(1.5),
            Cam { focus: Focus::Point(self.level.center + Vec3::Y * 2.0), yaw: 1.1, pitch: 30.0, dist: 44.0, dur: 7.5, wait: false },
            Wait(2.5),
            Say("Lio", "Mestra Odila... olhe para o céu. É o Sol!"),
            Wait(30.0),
            Do(Ev::GoEnding),
        ]
    }
}

/// Small helpers so scripts can reuse a level's intro lines.
trait SayParts {
    fn say_who(&self) -> &'static str;
    fn say_text(&self) -> &'static str;
}

impl SayParts for Step {
    fn say_who(&self) -> &'static str {
        match self {
            Step::Say(w, _) => w,
            _ => "",
        }
    }
    fn say_text(&self) -> &'static str {
        match self {
            Step::Say(_, t) => t,
            _ => "",
        }
    }
}
