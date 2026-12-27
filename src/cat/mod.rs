mod controller;
mod gesture;
mod pose;

pub use controller::CatController;

use crate::math::{Vec2, Vec3};

pub const SCALE_LARGE: f32 = 1.28;
#[cfg(test)]
pub const SCALE_XL: f32 = 1.62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coat {
    Black,
    Orange,
    White,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PawSide {
    Left,
    Right,
    Both,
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
    pub shadow_scale: f32,
    pub body_stretch: f32,
    pub roll_blend: f32,
    pub sleep_blend: f32,
}
