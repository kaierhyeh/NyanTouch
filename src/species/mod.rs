pub mod cat;

use tiny_skia::Pixmap;

use crate::math::Vec2;

/// Identifies the active desktop companion species (extensible for Shark, Red Panda, Round Sparrow, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeciesKind {
    Cat,
}

/// Mouse button interaction side passed to any `CompanionSpecies`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PawSide {
    Left,
    Right,
    Both,
}

/// Object-safe plugin contract shared by every desktop companion animal in **にゃんタッチ (NyanTouch)**.
///
/// New species (e.g. `src/species/shark/`, `src/species/red_panda/`, `src/species/sparrow/`)
/// implement this trait and reuse `crate::math`, `crate::render::sdf`, and `crate::render::shadow`
/// without modifying existing animals or the OS platform loop.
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

    // Simulation & per-frame rendering
    fn update(&mut self, dt: f32);
    fn render(&self, pixmap: &mut Pixmap);
    fn render_cursor_dot(&self, size: u32) -> Pixmap;
}
