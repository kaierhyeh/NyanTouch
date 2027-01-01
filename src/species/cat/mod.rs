mod controller;
mod gesture;
mod pose;

pub use controller::CatController;
pub use super::PawSide;

use tiny_skia::Pixmap;

use crate::math::{Vec2, Vec3};
use crate::render::{render_cat_with_appearance, render_cursor_dot_with_appearance};
use super::{CompanionSpecies, SoundCue, SpeciesKind};

pub const SCALE_LARGE: f32 = 1.28;
#[cfg(test)]
pub const SCALE_XL: f32 = 1.62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragStyle {
    /// Push a rolling golden yarn ball while dragging.
    YarnBall,
    /// Rip corrugated cardboard straight claw scratches along the drag path.
    Cardboard,
}

impl Default for DragStyle {
    fn default() -> Self {
        Self::YarnBall
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coat {
    Black,
    Orange,
    Bengal,
    Calico,
    MaineCoon,
    MaineCoonRed,
}

impl Coat {
    #[inline]
    pub fn is_maine_coon(self) -> bool {
        matches!(self, Coat::MaineCoon | Coat::MaineCoonRed)
    }
}

impl CompanionSpecies for CatController {
    fn kind(&self) -> SpeciesKind {
        SpeciesKind::Cat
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
        CatController::is_sleeping(self)
    }

    fn on_mouse_move(&mut self, pos: Vec2) {
        CatController::on_mouse_move(self, pos);
    }

    fn on_left_down(&mut self) {
        CatController::on_left_down(self);
    }

    fn on_left_up(&mut self) {
        CatController::on_left_up(self);
    }

    fn on_click(&mut self, side: PawSide) {
        CatController::on_click(self, side);
    }

    fn on_wheel(&mut self, delta: i32) {
        CatController::on_wheel(self, delta);
    }

    fn on_volume_key(&mut self, loud: bool) {
        CatController::on_volume_key(self, loud);
    }

    fn set_system_loading(&mut self, loading: bool) {
        CatController::set_system_loading(self, loading);
    }

    fn take_sound_cue(&mut self) -> Option<SoundCue> {
        self.pending_sound.take()
    }

    fn update(&mut self, dt: f32) {
        CatController::update(self, dt);
    }

    fn render(&self, pixmap: &mut Pixmap) {
        let pose = self.evaluate_pose();
        render_cat_with_appearance(
            pixmap,
            &pose,
            self.coat,
            &self.appearance,
            self.scale,
            self.show_bones,
        );
    }

    fn render_cursor_dot(&self, size: u32) -> Pixmap {
        render_cursor_dot_with_appearance(size, self.coat, &self.appearance)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EyeMode {
    Open,
    Blink,
    Drowsy(f32),
    Happy,
    Sleep,
    Dizzy,
}

#[derive(Clone, Copy, Debug)]
pub enum CatState {
    Idle,
    Walk,
    Trot,
    Run,
    Sit,
    LieDown,
    Sleep,
    WakeStretch {
        timer: f32,
        duration: f32,
    },
    Loading,
    PawSwat {
        side: PawSide,
        timer: f32,
        duration: f32,
    },
    Roll {
        turns: f32,
        target_turns: f32,
        speed: f32,
        curl: f32,
        finishing: bool,
    },
    Purr {
        timer: f32,
        duration: f32,
        base_yaw: f32,
    },
    Dizzy {
        timer: f32,
        duration: f32,
        base_yaw: f32,
    },
    Meow {
        timer: f32,
        duration: f32,
        loud: bool,
    },
    /// Eager crouching calibration with cute butt-wiggle when aiming at a high cursor target (> 220 px above).
    JumpPrep {
        timer: f32,
        duration: f32,
    },
    /// Snappy parabolic ballistic leap directly toward the cursor's position (height-adaptive).
    LeapPounce {
        timer: f32,
        crouch_dur: f32,
        air_dur: f32,
        land_dur: f32,
        start_pos: Vec2,
        target_pos: Vec2,
        peak_height: f32,
        super_leap: bool,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LegPose {
    pub shoulder: Vec3,
    pub knee: Vec3,
    /// Digitigrade backward-pointing ankle/hock (rear legs)
    pub hock: Option<Vec3>,
    /// Wrist/ankle base of foot
    pub paw: Vec3,
    /// Forward-pointing cat paw tip resting along the ground
    pub paw_tip: Vec3,
    pub radius: f32,
}

/// One continuous segment of the 3+3 corrugated-cardboard claw ribbon (screen-space px relative to cat origin).
#[derive(Clone, Copy, Debug)]
pub struct ScratchSeg {
    pub a: Vec2,
    pub b: Vec2,
    pub perp_a: Vec2,
    pub perp_b: Vec2,
    pub alpha_a: f32,
    pub alpha_b: f32,
    /// Permanent monotonic node ID so edge paper crumbs stay strictly anchored in world space.
    pub node_id: u32,
}

/// One flying or settled corrugated-cardboard paper shred particle (world-locked, relative to cat origin).
#[derive(Clone, Copy, Debug)]
pub struct CrumbRender {
    pub off: Vec2,
    pub z: f32,
    pub angle: f32,
    pub size: f32,
    pub color_kind: u8,
    pub alpha: f32,
}

/// Complete evaluated 3D pose ready for SDF + Marching Squares 2.5D sticker rendering.
#[derive(Clone, Debug)]
pub struct CatRigPose {
    pub spine: [Vec3; 5],
    pub spine_radii: [f32; 5],
    pub head: Vec3,
    pub head_rx: f32,
    pub head_ry: f32,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    pub ear_l: [Vec3; 4],
    pub ear_r: [Vec3; 4],
    pub ear_radii: [f32; 4],
    /// Order: FL, FR, BL, BR
    pub legs: [LegPose; 4],
    /// Constant-length 12-point natural feline tail
    pub tail: [Vec3; 12],
    pub eye_mode: EyeMode,
    #[allow(dead_code)]
    pub eye_look: Vec2,
    pub mouth_open: f32,
    pub fx_phase: f32,
    pub fx_zzz: f32,
    pub fx_hearts: f32,
    pub fx_purr: f32,
    pub fx_stars: f32,
    pub fx_loading: f32,
    pub fx_meow: Option<(f32, bool)>,
    pub fx_impact_l: Option<(Vec3, f32)>,
    pub fx_impact_r: Option<(Vec3, f32)>,
    /// 3D world-space rolling yarn ball: (world_pos, spin_angle, alpha, cat_yaw)
    pub fx_yarn: Option<(Vec3, f32, f32, f32)>,
    /// Transient 4-paw clean brake skid lines + rising dust on hard reversals: (screen_offset_px, dir, progress, alpha)
    pub fx_skids: Vec<(Vec2, Vec2, f32, f32)>,
    /// Continuous 3+3 corrugated-cardboard claw ribbon left while dragging in Cardboard mode.
    pub fx_scratches: Vec<ScratchSeg>,
    /// World-locked flying & settled cardboard paper shreds sprayed out from the scratching claws.
    pub fx_crumbs: Vec<CrumbRender>,
    /// Upward takeoff burst & speed-lines strength during LeapPounce launch (0..1)
    pub fx_leap_puff: f32,
    pub shadow_scale: f32,
    pub roll_blend: f32,
    pub sleep_blend: f32,
}
