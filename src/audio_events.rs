//! Sound events emitted by the game; the audio backend (if any) turns them into sound.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Blip,
    Select,
    Confirm,
    Light,
    Ember,
    Seed,
    Hurt,
    Flare,
    Push,
    Plate,
    Gate,
    Portal,
    BossHit,
    BossRoar,
    Orb,
    Pool,
    Victory,
    Thorns,
    Death,
    Step,
    Wind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Music {
    Silence,
    Title,
    Town,
    Forest,
    Desert,
    Boss,
    Dawn,
}
