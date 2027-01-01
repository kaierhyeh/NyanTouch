mod controller;
mod pose;
mod render;
#[cfg(test)]
mod tests;

pub use controller::SharkController;
pub use render::{render_shark, render_shark_cursor_dot_for_variant};
#[cfg(test)]
pub use render::render_shark_cursor_dot;

use tiny_skia::Pixmap;

use crate::math::{Vec2, Vec3};

use super::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};

/// Default scale matching NyanTouch's companion sizing.
pub const SHARK_SCALE_DEFAULT: f32 = 1.28;

/// Selectable shark looks for the Style (造型) area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SharkVariant {
    /// 經典藍鯊: sleek pointed snout, slate ocean-blue coat, creamy belly.
    #[default]
    Classic,
    /// 雙髻鯊: wide T-shaped cephalofoil with the eyes perched on the hammer tips.
    Hammerhead,
    /// 鯨鯊: broad flattened snout, wide front smile, creamy polka dots & pale grid lines.
    WhaleShark,
    /// 殺人鯨 / 虎鯨: glossy black body, tall dorsal fin, white eye patch & grey saddle.
    Orca,
}

pub const ALL_SHARK_VARIANTS: [SharkVariant; 4] = [
    SharkVariant::Classic,
    SharkVariant::Hammerhead,
    SharkVariant::WhaleShark,
    SharkVariant::Orca,
];

/// World-space tapered 3D capsule used for variant-specific head anatomy
/// (ogive snout, hammerhead cephalofoil, whale-shark broad snout lobes).
#[derive(Clone, Copy, Debug)]
pub struct SharkCap {
    pub a: Vec3,
    pub ra: f32,
    pub b: Vec3,
    pub rb: f32,
}

/// Expressive eye modes for the 2.5D stylized Shark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SharkEyeMode {
    Open,
    Blink,
    Happy,
    Sleep,
    Dizzy,
}

/// Clicking bite choreography style:
/// - `UpwardLunge` (75%): seamless 3D upward-pitched hydro-lunge & gaping chomp from current swim pose.
/// - `JawsBreach` (25%): dramatic *Jaws*-poster vertical breach rising from underneath the cursor!
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiteStyle {
    UpwardLunge,
    JawsBreach,
}

/// High-level behavioral state machine for `SharkController`.
#[derive(Clone, Copy, Debug)]
pub enum SharkState {
    /// Calmly hovering / idling near the cursor before settling into dorsal cruise.
    Idle,
    /// Actively swimming toward the cursor with S-wave propulsion & banking turns.
    Swim,
    /// High-speed cursor sprint (2x Cat run speed criteria: > 1040 enter, > 820 stay):
    /// shark dives beneath the waterline so only its fast-slicing dorsal fin & tail tip show!
    FastSwim,
    /// High-speed upward hydro-lunge or dramatic *Jaws* vertical breach chomp on click!
    Bite {
        timer: f32,
        duration: f32,
        side: PawSide,
        start_pos: Vec2,
        bite_pos: Vec2,
        aim_yaw: f32,
        style: BiteStyle,
    },
    /// Smooth 360° longitudinal barrel roll (`rotate_x`) triggered by mouse wheel.
    BarrelRoll {
        turns: f32,
        target_turns: f32,
        speed: f32,
    },
    /// Calm lazy dorsal-fin circling cruise over concentric water ripples when idle.
    DorsalCruise,
    /// Playful vocal chomp reaction on system volume key press.
    VolumeChomp {
        timer: f32,
        duration: f32,
        loud: bool,
    },
    /// Eager circular swim with water bubble dots while system is loading.
    Loading,
}

/// One movement-triggered bow-wake splash plume anchored where the dorsal fin sliced through water.
#[derive(Clone, Copy, Debug)]
pub struct SharkRipple {
    pub world_xz: Vec2,
    /// Normalized horizontal travel direction in world XZ when spawned.
    pub dir_xz: Vec2,
    pub progress: f32,
    pub alpha: f32,
    /// Fixed spawn-time hash seed for asymmetric, non-jittering droplet trajectories.
    pub seed: u32,
    /// Normalized turning yaw rate (`-1.0..=1.0`) at spawn for centrifugal outer-side spray bias.
    pub turn_bias: f32,
}

/// Complete evaluated 3D shark rig pose ready for 2.5D SDF + Marching Squares rendering.
#[derive(Clone, Debug)]
pub struct SharkRigPose {
    /// Selected look (anatomy + palette + markings).
    pub variant: SharkVariant,
    /// Extra variant head capsules (included in silhouette, shadow and 3D surface queries).
    pub head_caps: Vec<SharkCap>,
    /// Hammerhead cephalofoil chain `[tip_l, mid_l, center, mid_r, tip_r]` with radii.
    pub hammer: Option<([Vec3; 5], [f32; 5])>,

    /// 8-node landmark spine from snout tip (`0`) through head (`1`), chest (`2`), dorsal (`3`),
    /// hind torso (`4`), pelvic (`5`), peduncle (`6`), to caudal base (`7`).
    pub spine: [Vec3; 8],
    pub spine_radii: [f32; 8],
    /// 15-joint high-articulation flexible spine (8 landmarks + 7 intermediate joints) for silky curved turns.
    pub spine_smooth: [Vec3; 15],
    pub spine_smooth_radii: [f32; 15],
    /// Local lateral S-wave offset at each landmark spine node (for tests & shading).
    pub spine_wave_z: [f32; 8],

    /// Iconic curved triangular dorsal fin: `[front_base, mid_front, swept_tip, mid_back, back_base]`.
    pub dorsal: [Vec3; 5],
    pub dorsal_radii: [f32; 5],

    /// Swept left pectoral fin: `[front_root, mid_wing, wing_tip, back_root]`.
    pub pec_l: [Vec3; 4],
    /// Swept right pectoral fin: `[front_root, mid_wing, wing_tip, back_root]`.
    pub pec_r: [Vec3; 4],
    pub pec_radii: [f32; 4],

    /// Small pelvic fins: `[root, tip]` for left & right.
    pub pelvic_l: [Vec3; 2],
    pub pelvic_r: [Vec3; 2],
    pub pelvic_radii: [f32; 2],

    /// Asymmetric lunate crescent caudal (tail) fin (upper lobe noticeably longer than lower lobe):
    /// `[root, upper_mid, upper_tip, lower_mid, lower_tip, notch]`.
    pub caudal: [Vec3; 6],
    pub caudal_radii: [f32; 6],

    /// Body orientation (used for 3D countershading belly, eyes, gills, and open mouth).
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Per-spine-node longitudinal roll angle (enables head-first progressive corkscrew `BarrelRoll`!).
    pub spine_rolls: [f32; 8],
    /// Head yaw/pitch including subtle S-wave head deflection.
    pub head_yaw: f32,
    pub head_pitch: f32,

    /// Eye expression & look offset.
    pub eye_mode: SharkEyeMode,
    pub eye_look: Vec2,

    /// Open mouth amount (`0.0` closed smile .. `1.0` wide playful bite chomp).
    pub mouth_open: f32,
    /// Active click-bite style (`Some` during `Bite` to enable dramatic arched maw & double-row teeth).
    pub bite_style: Option<BiteStyle>,
    /// Perspective breach zoom multiplier (`1.0` normal, up to `1.16`–`1.32` during upward lunge / *Jaws* breach!).
    pub breach_scale: f32,
    /// Cheek blush intensity (`0.0..=1.0`).
    pub blush: f32,

    /// Submergence factor for dorsal-fin circling idle / fast-swim (`0.0` full shark .. `1.0` dorsal + tail tip).
    pub submerge: f32,
    /// True when sprinting in `FastSwim` (drives livelier dynamic idle-style splash & deeper turn flex).
    pub is_fast_swim: bool,
    /// World-space waterline height when submerged (`y` plane sliced by dorsal fin).
    pub water_y: f32,
    /// World-space center of the concentric water ripples.
    pub ripple_center: Vec3,
    /// Movement-triggered expanding water ripples spawned only as the shark glides through water.
    pub ripples: Vec<SharkRipple>,
    /// Continuous phase for splash effects.
    pub fx_phase: f32,

    /// Playful bite comic spark FX `(world_pos, alpha)`.
    pub fx_bite_spark: Option<(Vec3, f32)>,
    /// Barrel roll water splash intensity (`0.0..=1.0`) and spin direction (`+1.0` / `-1.0`).
    pub fx_roll_splash: f32,
    pub fx_roll_dir: f32,
    /// Volume key speech bubble `(alpha, loud)`.
    pub fx_volume_bubble: Option<(f32, bool)>,
    /// System loading bubble indicator intensity (`0.0..=1.0`).
    pub fx_loading: f32,
    /// Shadow opacity multiplier (fades slightly during barrel roll hop).
    pub shadow_scale: f32,
}

impl CompanionSpecies for SharkController {
    fn kind(&self) -> SpeciesKind {
        SpeciesKind::Shark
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
        SharkController::is_sleeping(self)
    }

    fn on_mouse_move(&mut self, pos: Vec2) {
        SharkController::on_mouse_move(self, pos);
    }

    fn on_left_down(&mut self) {
        SharkController::on_left_down(self);
    }

    fn on_left_up(&mut self) {
        SharkController::on_left_up(self);
    }

    fn on_click(&mut self, side: PawSide) {
        SharkController::on_click(self, side);
    }

    fn on_wheel(&mut self, delta: i32) {
        SharkController::on_wheel(self, delta);
    }

    fn on_volume_key(&mut self, loud: bool) {
        SharkController::on_volume_key(self, loud);
    }

    fn set_system_loading(&mut self, loading: bool) {
        SharkController::set_system_loading(self, loading);
    }

    fn take_sound_cue(&mut self) -> Option<SoundCue> {
        self.pending_sound.take()
    }

    fn update(&mut self, dt: f32) {
        SharkController::update(self, dt);
    }

    fn render(&self, pixmap: &mut Pixmap) {
        let pose = self.evaluate_pose();
        render_shark(pixmap, &pose, self.scale, self.show_bones);
    }

    fn render_cursor_dot(&self, size: u32) -> Pixmap {
        render_shark_cursor_dot_for_variant(size, self.variant)
    }
}
