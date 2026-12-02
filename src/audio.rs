#![cfg_attr(not(feature = "audio"), allow(dead_code))]
//! Procedural audio: a tiny synthesizer that plays every sound effect and a
//! generative soundtrack per phase. No audio files - everything is oscillators,
//! envelopes and an echo. Output goes through `cpal` (feature "audio", on by default).

use crate::audio_events::{Music, Sfx};

#[derive(Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Tri,
    Square,
    Saw,
    Noise,
}

#[derive(Clone, Copy)]
struct Voice {
    wave: Wave,
    f0: f32,
    f1: f32,
    t: f32,
    dur: f32,
    attack: f32,
    vol: f32,
    delay: f32,
    phase: f32,
    noise: u32,
    music: bool,
}

impl Voice {
    fn new(wave: Wave, f0: f32, f1: f32, dur: f32, vol: f32) -> Self {
        Self { wave, f0, f1, t: 0.0, dur, attack: 0.005, vol, delay: 0.0, phase: 0.0, noise: 0x1234_5678, music: false }
    }
    fn att(mut self, a: f32) -> Self {
        self.attack = a;
        self
    }
    fn after(mut self, d: f32) -> Self {
        self.delay = d;
        self
    }
    fn sample(&mut self, dt: f32) -> f32 {
        if self.delay > 0.0 {
            self.delay -= dt;
            return 0.0;
        }
        let k = (self.t / self.dur).min(1.0);
        let f = self.f0 * (self.f1 / self.f0).powf(k);
        self.phase = (self.phase + f * dt).fract();
        let p = self.phase;
        let s = match self.wave {
            Wave::Sine => (p * std::f32::consts::TAU).sin(),
            Wave::Tri => 4.0 * (p - 0.5).abs() - 1.0,
            Wave::Square => {
                if p < 0.5 {
                    0.6
                } else {
                    -0.6
                }
            }
            Wave::Saw => (2.0 * p - 1.0) * 0.6,
            Wave::Noise => {
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        };
        let env = if self.t < self.attack { self.t / self.attack } else { (1.0 - (self.t - self.attack) / (self.dur - self.attack).max(0.001)).max(0.0).powi(2) };
        self.t += dt;
        s * env * self.vol
    }
    fn done(&self) -> bool {
        self.delay <= 0.0 && self.t >= self.dur
    }
}

fn midi(n: i32) -> f32 {
    440.0 * 2f32.powf((n - 69) as f32 / 12.0)
}

fn sfx_voices(s: Sfx) -> Vec<Voice> {
    use Wave::*;
    let v = Voice::new;
    match s {
        Sfx::Blip => vec![v(Square, 880.0, 880.0, 0.03, 0.05)],
        Sfx::Select => vec![v(Square, 660.0, 990.0, 0.06, 0.08)],
        Sfx::Confirm => vec![v(Square, 523.0, 523.0, 0.07, 0.09), v(Square, 784.0, 784.0, 0.1, 0.09).after(0.06)],
        Sfx::Step => vec![v(Noise, 400.0, 200.0, 0.04, 0.025)],
        Sfx::Light => vec![
            v(Noise, 800.0, 300.0, 0.35, 0.12).att(0.05),
            v(Sine, midi(72), midi(72), 0.5, 0.12),
            v(Sine, midi(76), midi(76), 0.5, 0.1).after(0.08),
            v(Sine, midi(79), midi(79), 0.7, 0.1).after(0.16),
        ],
        Sfx::Ember => vec![v(Tri, midi(84), midi(84), 0.15, 0.12), v(Tri, midi(88), midi(88), 0.15, 0.12).after(0.07), v(Tri, midi(91), midi(91), 0.3, 0.12).after(0.14)],
        Sfx::Seed => vec![
            v(Sine, midi(72), midi(72), 0.8, 0.12),
            v(Sine, midi(79), midi(79), 0.8, 0.1).after(0.1),
            v(Sine, midi(84), midi(84), 1.0, 0.1).after(0.2),
            v(Sine, midi(88), midi(88), 1.4, 0.1).after(0.3),
        ],
        Sfx::Hurt => vec![v(Square, 220.0, 70.0, 0.25, 0.16), v(Noise, 600.0, 100.0, 0.2, 0.1)],
        Sfx::Death => vec![v(Tri, midi(60), midi(60), 0.4, 0.15), v(Tri, midi(56), midi(56), 0.4, 0.15).after(0.3), v(Tri, midi(53), midi(41), 1.2, 0.15).after(0.6)],
        Sfx::Flare => vec![v(Noise, 3000.0, 600.0, 0.45, 0.12).att(0.02), v(Sine, 300.0, 1200.0, 0.3, 0.12), v(Tri, midi(84), midi(84), 0.4, 0.06).after(0.05)],
        Sfx::Push => vec![v(Noise, 200.0, 90.0, 0.25, 0.14).att(0.03), v(Sine, 70.0, 50.0, 0.2, 0.15)],
        Sfx::Plate => vec![v(Sine, midi(67), midi(67), 0.6, 0.12), v(Sine, midi(74), midi(74), 0.8, 0.1).after(0.1)],
        Sfx::Gate => vec![v(Noise, 120.0, 60.0, 2.2, 0.16).att(0.3), v(Sine, 55.0, 40.0, 2.4, 0.18).att(0.2)],
        Sfx::Portal => vec![
            v(Sine, midi(72), midi(72), 1.2, 0.1),
            v(Sine, midi(76), midi(76), 1.2, 0.09).after(0.12),
            v(Sine, midi(79), midi(79), 1.2, 0.09).after(0.24),
            v(Sine, midi(84), midi(84), 1.8, 0.09).after(0.36),
        ],
        Sfx::Thorns => vec![v(Noise, 900.0, 200.0, 1.6, 0.1).att(0.4), v(Tri, midi(60), midi(72), 1.6, 0.08).att(0.5)],
        Sfx::BossHit => vec![v(Noise, 1500.0, 80.0, 0.8, 0.2), v(Saw, 160.0, 40.0, 0.9, 0.18), v(Sine, midi(84), midi(84), 0.6, 0.08)],
        Sfx::BossRoar => vec![v(Saw, 90.0, 45.0, 1.4, 0.16).att(0.2), v(Noise, 300.0, 80.0, 1.3, 0.14).att(0.3), v(Saw, 95.0, 44.0, 1.4, 0.12).att(0.25)],
        Sfx::Orb => vec![v(Sine, 500.0, 180.0, 0.35, 0.1), v(Tri, 520.0, 190.0, 0.35, 0.06)],
        Sfx::Wind => vec![v(Noise, 400.0, 1800.0, 1.4, 0.09).att(0.5), v(Sine, midi(55), midi(50), 1.2, 0.04).att(0.4)],
        Sfx::Pool => vec![v(Noise, 200.0, 400.0, 1.2, 0.08).att(0.8)],
        Sfx::Victory => {
            let mut out = Vec::new();
            for (i, n) in [60, 64, 67, 72, 76, 79, 84].iter().enumerate() {
                out.push(v(Tri, midi(*n), midi(*n), 1.6, 0.08).after(i as f32 * 0.09));
                out.push(v(Sine, midi(*n + 12), midi(*n + 12), 1.2, 0.04).after(i as f32 * 0.09));
            }
            out
        }
    }
}

struct Track {
    bpm: f32,
    root: i32,
    scale: &'static [i32],
    prog: &'static [i32],
    arp: Option<Wave>,
    bass: Option<Wave>,
    bell: f32,
    hats: bool,
    vol: f32,
}

fn track(m: Music) -> Option<Track> {
    const MAJ: &[i32] = &[0, 2, 4, 5, 7, 9, 11];
    const LYD: &[i32] = &[0, 2, 4, 6, 7, 9, 11];
    const DOR: &[i32] = &[0, 2, 3, 5, 7, 9, 10];
    const MIN: &[i32] = &[0, 2, 3, 5, 7, 8, 10];
    const PHR: &[i32] = &[0, 1, 4, 5, 7, 8, 10];
    const HAR: &[i32] = &[0, 2, 3, 5, 7, 8, 11];
    Some(match m {
        Music::Silence => return None,
        Music::Title => Track { bpm: 70.0, root: 57, scale: DOR, prog: &[0, 5, 3, 4], arp: None, bass: Some(Wave::Sine), bell: 0.35, hats: false, vol: 0.9 },
        Music::Town => Track { bpm: 92.0, root: 53, scale: LYD, prog: &[0, 1, 5, 4], arp: Some(Wave::Tri), bass: Some(Wave::Sine), bell: 0.25, hats: false, vol: 0.8 },
        Music::Forest => Track { bpm: 76.0, root: 50, scale: MIN, prog: &[0, 5, 6, 4], arp: Some(Wave::Sine), bass: Some(Wave::Sine), bell: 0.3, hats: false, vol: 0.85 },
        Music::Desert => Track { bpm: 100.0, root: 52, scale: PHR, prog: &[0, 1, 0, 6], arp: Some(Wave::Square), bass: Some(Wave::Tri), bell: 0.18, hats: true, vol: 0.7 },
        Music::Boss => Track { bpm: 128.0, root: 48, scale: HAR, prog: &[0, 5, 3, 4], arp: Some(Wave::Square), bass: Some(Wave::Saw), bell: 0.1, hats: true, vol: 0.75 },
        Music::Dawn => Track { bpm: 80.0, root: 60, scale: MAJ, prog: &[0, 4, 5, 3], arp: Some(Wave::Tri), bass: Some(Wave::Sine), bell: 0.4, hats: false, vol: 0.85 },
    })
}

pub struct Synth {
    rate: f32,
    voices: Vec<Voice>,
    music: Music,
    track: Option<Track>,
    step: u64,
    step_t: f32,
    gain: f32,
    pending: Option<Music>,
    echo: Vec<f32>,
    echo_i: usize,
    rng: u32,
    pub muted: bool,
}

impl Synth {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            voices: Vec::with_capacity(128),
            music: Music::Silence,
            track: None,
            step: 0,
            step_t: 0.0,
            gain: 1.0,
            pending: None,
            echo: vec![0.0; (rate * 0.36) as usize],
            echo_i: 0,
            rng: 0x9E37_79B9,
            muted: false,
        }
    }

    pub fn play(&mut self, s: Sfx) {
        for v in sfx_voices(s) {
            if self.voices.len() < 96 {
                self.voices.push(v);
            }
        }
    }

    pub fn set_music(&mut self, m: Music) {
        if m != self.music && self.pending != Some(m) {
            self.pending = Some(m);
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    fn note(&mut self, wave: Wave, n: i32, dur: f32, vol: f32, attack: f32) {
        if self.voices.len() < 120 {
            let mut v = Voice::new(wave, midi(n), midi(n), dur, vol * self.gain).att(attack);
            v.music = true;
            self.voices.push(v);
        }
    }

    fn tick_music(&mut self) {
        let Some(tr) = &self.track else { return };
        let (root, scale, prog, arp, bass, bell, hats, vol) = (tr.root, tr.scale, tr.prog, tr.arp, tr.bass, tr.bell, tr.hats, tr.vol);
        let sixteenth = 60.0 / tr.bpm / 4.0;
        let bar = (self.step / 16) as usize;
        let s = (self.step % 16) as i32;
        let deg = prog[bar % prog.len()];
        let tone = |d: i32| -> i32 {
            let len = scale.len() as i32;
            root + scale[d.rem_euclid(len) as usize] + 12 * d.div_euclid(len)
        };
        let chord = [tone(deg), tone(deg + 2), tone(deg + 4)];
        if s == 0 {
            for (i, n) in chord.iter().enumerate() {
                self.note(Wave::Tri, *n, sixteenth * 16.0, 0.035 * vol, 0.6 + i as f32 * 0.1);
            }
        }
        if let Some(b) = bass {
            let hits: &[i32] = if hats { &[0, 3, 6, 8, 11, 14] } else { &[0, 8] };
            if hits.contains(&s) {
                let len = if hats { sixteenth * 2.5 } else { sixteenth * 7.0 };
                self.note(b, chord[0] - 12, len, 0.09 * vol, 0.01);
            }
        }
        if let Some(a) = arp {
            if s % 2 == 0 {
                let pat = [0usize, 1, 2, 1, 2, 0, 1, 2];
                let idx = pat[(s / 2) as usize % 8];
                let oct = if (s / 2) % 4 == 3 { 12 } else { 0 };
                let v = if a == Wave::Square { 0.022 } else { 0.045 };
                self.note(a, chord[idx] + 12 + oct, sixteenth * 2.2, v * vol, 0.004);
            }
        }
        if hats && s % 4 == 2 {
            let mut v = Voice::new(Wave::Noise, 8000.0, 6000.0, 0.05, 0.03 * vol * self.gain);
            v.music = true;
            self.voices.push(v);
        }
        if s % 2 == 0 && self.rand() < bell * 0.5 {
            let d = deg + 7 + [0, 2, 4, 1, 3, 5][(self.rand() * 6.0) as usize % 6];
            self.note(Wave::Sine, tone(d), sixteenth * 10.0, 0.05 * vol, 0.004);
        }
        let _ = sixteenth;
    }

    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let dt = 1.0 / self.rate;
        for frame in out.chunks_mut(channels) {
            // crossfade between tracks
            if let Some(p) = self.pending {
                self.gain -= dt * 1.2;
                if self.gain <= 0.0 {
                    self.gain = 0.0;
                    self.music = p;
                    self.pending = None;
                    self.track = track(p);
                    self.step = 0;
                    self.step_t = 0.0;
                    self.voices.retain(|v| !v.music);
                }
            } else {
                self.gain = (self.gain + dt * 0.8).min(1.0);
            }
            if let Some(tr) = &self.track {
                let sixteenth = 60.0 / tr.bpm / 4.0;
                self.step_t += dt;
                if self.step_t >= sixteenth {
                    self.step_t -= sixteenth;
                    self.tick_music();
                    self.step += 1;
                }
            }
            let mut s = 0.0;
            for v in &mut self.voices {
                s += v.sample(dt);
            }
            // echo for space
            let e = self.echo[self.echo_i];
            let y = s + e * 0.32;
            self.echo[self.echo_i] = s * 0.6 + e * 0.38;
            self.echo_i = (self.echo_i + 1) % self.echo.len();
            let y = if self.muted { 0.0 } else { (y * 1.4).tanh() * 0.8 };
            for c in frame.iter_mut() {
                *c = y;
            }
        }
        self.voices.retain(|v| !v.done());
    }
}

#[cfg(feature = "audio")]
mod backend {
    use super::Synth;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::mpsc::{channel, Receiver, Sender};

    pub enum Cmd {
        Sfx(crate::audio_events::Sfx),
        Music(crate::audio_events::Music),
        Mute,
    }

    pub struct Out {
        pub tx: Sender<Cmd>,
        _stream: cpal::Stream,
    }

    fn run<T: cpal::SizedSample + cpal::FromSample<f32>>(device: &cpal::Device, config: &cpal::StreamConfig, rx: Receiver<Cmd>) -> Option<cpal::Stream> {
        let channels = config.channels as usize;
        let mut synth = Synth::new(config.sample_rate.0 as f32);
        let mut buf: Vec<f32> = Vec::new();
        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    while let Ok(c) = rx.try_recv() {
                        match c {
                            Cmd::Sfx(s) => synth.play(s),
                            Cmd::Music(m) => synth.set_music(m),
                            Cmd::Mute => synth.muted = !synth.muted,
                        }
                    }
                    buf.resize(data.len(), 0.0);
                    synth.render(&mut buf, channels);
                    for (d, s) in data.iter_mut().zip(buf.iter()) {
                        *d = T::from_sample(*s);
                    }
                },
                |e| log::warn!("audio stream error: {e}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(stream)
    }

    pub fn open() -> Option<Out> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let cfg = device.default_output_config().ok()?;
        let format = cfg.sample_format();
        let config: cpal::StreamConfig = cfg.into();
        let (tx, rx) = channel();
        let stream = match format {
            cpal::SampleFormat::F32 => run::<f32>(&device, &config, rx),
            cpal::SampleFormat::I16 => run::<i16>(&device, &config, rx),
            cpal::SampleFormat::U16 => run::<u16>(&device, &config, rx),
            cpal::SampleFormat::I32 => run::<i32>(&device, &config, rx),
            _ => None,
        }?;
        Some(Out { tx, _stream: stream })
    }
}

/// Front-end used by the game loop. Silently does nothing if no audio device exists.
pub struct Audio {
    #[cfg(feature = "audio")]
    out: Option<backend::Out>,
    last_music: Option<Music>,
}

impl Audio {
    pub fn new() -> Self {
        #[cfg(feature = "audio")]
        {
            let out = backend::open();
            if out.is_none() {
                log::warn!("no audio output device; running silent");
            }
            Self { out, last_music: None }
        }
        #[cfg(not(feature = "audio"))]
        Self { last_music: None }
    }

    pub fn disabled() -> Self {
        Self {
            #[cfg(feature = "audio")]
            out: None,
            last_music: None,
        }
    }

    pub fn play(&mut self, s: Sfx) {
        #[cfg(feature = "audio")]
        if let Some(o) = &self.out {
            let _ = o.tx.send(backend::Cmd::Sfx(s));
        }
        let _ = s;
    }

    pub fn music(&mut self, m: Music) {
        if self.last_music == Some(m) {
            return;
        }
        self.last_music = Some(m);
        #[cfg(feature = "audio")]
        if let Some(o) = &self.out {
            let _ = o.tx.send(backend::Cmd::Music(m));
        }
    }

    pub fn toggle_mute(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(o) = &self.out {
            let _ = o.tx.send(backend::Cmd::Mute);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_is_finite_and_bounded() {
        let mut s = Synth::new(44100.0);
        let mut buf = vec![0.0f32; 4410 * 2];
        for m in [Music::Title, Music::Town, Music::Forest, Music::Desert, Music::Boss, Music::Dawn] {
            s.set_music(m);
            for sfx in [Sfx::Light, Sfx::Victory, Sfx::BossHit, Sfx::Hurt, Sfx::Flare] {
                s.play(sfx);
            }
            for _ in 0..30 {
                s.render(&mut buf, 2);
                assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
            }
        }
        assert!(buf.iter().any(|v| v.abs() > 0.001), "should produce sound");
    }
}
