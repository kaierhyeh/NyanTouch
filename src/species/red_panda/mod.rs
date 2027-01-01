mod controller;
mod gesture;
mod pose;
mod render;
mod surface3d;
#[cfg(test)]
mod tests;

pub use controller::RedPandaController;

use tiny_skia::Pixmap;

use crate::math::{Vec2, Vec3};
use super::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};

pub const SCALE_DEFAULT: f32 = 1.28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedPandaEyeMode {
    Open,
    Blink,
    FierceCute,
    Happy,
    Sleep,
}

#[derive(Clone, Copy, Debug)]
pub enum RedPandaState {
    Idle,
    Walk,
    Trot,
    Sit,
    Sleep,
    /// Iconic adorable red panda standing intimidation pose:
    /// rears upright onto hind feet with thick ringed tail propped behind,
    /// raises BOTH front paws high & wide overhead with spread paw pads & comic sparks!
    StandingThreat {
        timer: f32,
        duration: f32,
        from_shake: bool,
    },
    /// Playful single-paw swipe + curious little bounce (left/right click).
    PawSwipe {
        side: PawSide,
        timer: f32,
        duration: f32,
    },
    /// Playful spin / tail-chase hop (mouse wheel).
    SpinHop {
        timer: f32,
        duration: f32,
        dir: f32,
        start_yaw: f32,
    },
    /// Cute vocal huff/chirp reaction (volume key).
    Chirp {
        timer: f32,
        duration: f32,
        loud: bool,
    },
    Loading,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RedPandaLeg {
    pub shoulder: Vec3,
    pub knee: Vec3,
    pub hock: Option<Vec3>,
    pub paw: Vec3,
    pub paw_tip: Vec3,
    pub radius: f32,
    /// Spread/open paw factor (0..1) used to display cute spread paw pads when standing in threat!
    pub pad_spread: f32,
}

/// Complete evaluated 3D pose for the Red Panda, ready for 2.5D SDF sticker rendering.
#[derive(Clone, Debug)]
pub struct RedPandaRigPose {
    pub spine: [Vec3; 5],
    pub spine_radii: [f32; 5],
    pub body_yaw: f32,
    pub head: Vec3,
    pub head_rx: f32,
    pub head_ry: f32,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    /// Rounded fluffy ears (3 segments from base to rounded tip)
    pub ear_l: [Vec3; 3],
    pub ear_r: [Vec3; 3],
    pub ear_radii: [f32; 3],
    /// Order: FL, FR, BL, BR
    pub legs: [RedPandaLeg; 4],
    /// Plush 14-node ringed long tail
    pub tail: [Vec3; 14],
    pub eye_mode: RedPandaEyeMode,
    pub eye_look: Vec2,
    pub mouth_open: f32,
    pub threat_blend: f32,
    pub threat_spark: f32,
    pub sleep_blend: f32,
    pub fx_phase: f32,
    pub fx_zzz: f32,
    pub fx_loading: f32,
    pub fx_impact: Option<(Vec3, f32)>,
    pub fx_chirp: Option<(f32, bool)>,
    pub shadow_scale: f32,
}

impl CompanionSpecies for RedPandaController {
    fn kind(&self) -> SpeciesKind {
        SpeciesKind::RedPanda
    }

    fn pos(&self) -> Vec2 {
        self.pos
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale.clamp(crate::ui::SCALE_CUSTOM_MIN, crate::ui::SCALE_CUSTOM_MAX);
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    fn show_dot(&self) -> bool {
        self.show_dot
    }

    fn set_show_dot(&mut self, show: bool) {
        self.show_dot = show;
    }

    fn show_bones(&self) -> bool {
        self.show_bones
    }

    fn set_show_bones(&mut self, show: bool) {
        self.show_bones = show;
    }

    fn is_sleeping(&self) -> bool {
        RedPandaController::is_sleeping(self)
    }

    fn on_mouse_move(&mut self, pos: Vec2) {
        RedPandaController::on_mouse_move(self, pos);
    }

    fn on_left_down(&mut self) {
        RedPandaController::on_left_down(self);
    }

    fn on_left_up(&mut self) {
        RedPandaController::on_left_up(self);
    }

    fn on_click(&mut self, side: PawSide) {
        RedPandaController::on_click(self, side);
    }

    fn on_wheel(&mut self, delta: i32) {
        RedPandaController::on_wheel(self, delta);
    }

    fn on_volume_key(&mut self, loud: bool) {
        RedPandaController::on_volume_key(self, loud);
    }

    fn set_system_loading(&mut self, loading: bool) {
        RedPandaController::set_system_loading(self, loading);
    }

    fn take_sound_cue(&mut self) -> Option<SoundCue> {
        self.pending_sound.take()
    }

    fn update(&mut self, dt: f32) {
        RedPandaController::update(self, dt);
    }

    fn render(&self, pixmap: &mut Pixmap) {
        let pose = self.evaluate_pose();
        render::render_red_panda(pixmap, &pose, self.scale, self.show_bones);
    }

    fn render_cursor_dot(&self, size: u32) -> Pixmap {
        render::render_red_panda_cursor_dot(size)
    }
}
