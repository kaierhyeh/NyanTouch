pub mod appearance;
pub mod cat;
#[allow(dead_code)]
pub mod red_panda;
#[allow(dead_code)]
pub mod shark;
#[allow(dead_code)]
pub mod sparrow;

use tiny_skia::Pixmap;

use crate::math::Vec2;

/// Identifies the active desktop companion species (Cat, Shark, Red Panda, Round Sparrow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeciesKind {
    Cat,
    Shark,
    RedPanda,
    Sparrow,
}

pub const ALL_SPECIES: [SpeciesKind; 4] = [
    SpeciesKind::Cat,
    SpeciesKind::Shark,
    SpeciesKind::RedPanda,
    SpeciesKind::Sparrow,
];

/// Mouse button interaction side passed to any `CompanionSpecies`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PawSide {
    Left,
    Right,
    Both,
}

/// Lightweight sound cues emitted by companions (played optionally by the platform audio backend).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SoundCue {
    Meow,
    Purr,
    PawTap,
    Chirp,
    /// Real bird chirp exclusively assigned per `SparrowVariant` voice bank.
    BirdChirp(sparrow::SparrowVariant),
}

/// Object-safe plugin contract shared by every desktop companion animal in **にゃんタッチ (NyanTouch)**.
#[allow(dead_code)]
pub trait CompanionSpecies {
    fn kind(&self) -> SpeciesKind;

    fn pos(&self) -> Vec2;
    fn scale(&self) -> f32;
    fn set_scale(&mut self, scale: f32);

    fn paused(&self) -> bool;
    fn set_paused(&mut self, paused: bool);

    fn show_dot(&self) -> bool;
    fn set_show_dot(&mut self, show: bool);

    fn show_bones(&self) -> bool;
    fn set_show_bones(&mut self, show: bool);

    /// Returns `true` when resting/asleep so the platform loop can drop frame pacing to save power.
    fn is_sleeping(&self) -> bool;

    // Global desktop input events
    fn on_mouse_move(&mut self, pos: Vec2);
    fn on_left_down(&mut self);
    fn on_left_up(&mut self);
    fn on_click(&mut self, side: PawSide);
    fn on_wheel(&mut self, delta: i32);
    fn on_volume_key(&mut self, loud: bool);
    fn set_system_loading(&mut self, loading: bool);

    /// Consumes the latest pending sound cue, if any, triggered by recent actions.
    fn take_sound_cue(&mut self) -> Option<SoundCue> {
        None
    }

    // Simulation & per-frame rendering
    fn update(&mut self, dt: f32);
    fn render(&self, pixmap: &mut Pixmap);
    fn render_cursor_dot(&self, size: u32) -> Pixmap;
}

/// Polymorphic factory instantiating any registered `CompanionSpecies`.
#[allow(dead_code)]
pub fn create_species(kind: SpeciesKind, start_pos: Vec2) -> Box<dyn CompanionSpecies> {
    match kind {
        SpeciesKind::Cat => Box::new(cat::CatController::new(start_pos)),
        SpeciesKind::Shark => Box::new(shark::SharkController::new(start_pos)),
        SpeciesKind::RedPanda => Box::new(red_panda::RedPandaController::new(start_pos)),
        SpeciesKind::Sparrow => Box::new(sparrow::SparrowController::new(start_pos)),
    }
}
