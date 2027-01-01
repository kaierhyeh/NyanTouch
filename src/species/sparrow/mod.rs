//! Round Sparrow (球雀 / 球球啾) desktop companion species for **にゃんタッチ (NyanTouch)**.
//!
//! Features an ultra-plump "球球啾" mochi-orb silhouette with 8 Chinese songbird variants
//! (`SparrowVariant`) and full interactive behaviors:
//! - Both-feet rhythmic hopping (`SparrowState::Hop`) on slow/moderate movement
//! - Rapid wing-flap low glide (`SparrowState::FlapGlide`) on fast cursor chasing
//! - Head-tilt rapid ground pecking (`SparrowState::Peck`) on clicks (chains on rapid clicks)
//! - Whole-ball rolling tumble (`SparrowState::Roll`) on mouse wheel
//! - Ultra-round mochi puff-ball sleep (`SparrowState::Sleep`) with tucked feet & breathing
//! - Cheerful chirp hop (`SparrowState::Chirp`) on volume keys & curious head-tilt on loading

mod controller;
mod pose;
mod render;
#[cfg(test)]
mod tests;

pub use controller::SparrowController;
#[allow(unused_imports)]
pub use render::{render_sparrow, render_sparrow_cursor_dot, render_sparrow_cursor_dot_variant};

use tiny_skia::Pixmap;

use crate::math::{Vec2, Vec3};
use super::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};

/// Default visual scale matching the Cat's desktop presence.
pub const SCALE_DEFAULT: f32 = 1.28;

/// All 8 cute round "球球啾" songbird variants from the reference sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SparrowVariant {
    /// 樹麻雀 — warm chestnut cap, dark eye mask, white cheek + cheek dot, sandy-beige belly.
    #[default]
    TreeSparrow,
    /// 北長尾山雀 (雪之妖精) — pure snow-white puffball, ultra-minimal eyes, blush-dark wing.
    LongTailedTit,
    /// 紅頭長尾山雀 — rust-orange crown & broad chest band, black bandit mask, white chin.
    BlackThroatedTit,
    /// 灰藍山雀 — snow-white crown & belly, delicate sky-blue eye stripe & cobalt-white wing.
    AzureTit,
    /// 紅耳鵯 — tall pointed dark head crest, white cheek, crimson-red ear whisker, cream-peach belly.
    RedWhiskeredBulbul,
    /// 家燕 — glossy deep navy back & forked tail, rust forehead & throat, slate chest band, white belly.
    BarnSwallow,
    /// 大山雀 — glossy jet-black hood, crisp white cheeks, butter-yellow belly with vertical black necktie.
    GreatTit,
    /// 棕背伯勞 — cool silver-grey crown, black bandit mask, cinnamon flanks, tall upright black tail.
    LongTailedShrike,
}

/// Ordered list of all 8 `SparrowVariant`s.
pub const ALL_SPARROW_VARIANTS: [SparrowVariant; 8] = [
    SparrowVariant::TreeSparrow,
    SparrowVariant::LongTailedTit,
    SparrowVariant::BlackThroatedTit,
    SparrowVariant::AzureTit,
    SparrowVariant::RedWhiskeredBulbul,
    SparrowVariant::BarnSwallow,
    SparrowVariant::GreatTit,
    SparrowVariant::LongTailedShrike,
];

/// Sparrow eye expression modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparrowEyeMode {
    /// Shiny dark bead eye with crisp white catchlight glint.
    Open,
    /// Brief blink closed arc (`u u`).
    Blink,
    /// Cozy sleeping closed arc (`u u`).
    Sleep,
    /// Joyful upward curved happy arc (`^ ^`) during chirps.
    Happy,
    /// Slightly squinted focused bead eye while pecking or rolling.
    Focused,
}

/// High-level behavioral state machine of the Round Sparrow.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub enum SparrowState {
    Idle,
    /// Slow/moderate movement: rhythmic both-feet hopping ("蹦、蹦、蹦").
    Hop,
    /// High-speed cursor chase: spread short wings, rapid ~20 Hz wing-flap low glide.
    FlapGlide,
    /// Click interaction: curious head-tilt + rapid ground peck (chains on repeated clicks).
    Peck {
        timer: f32,
        duration: f32,
        tilt_sign: f32,
        combo: u32,
    },
    /// Scroll wheel interaction: tuck legs/wings and tumble the whole puff-ball in place.
    Roll {
        turns: f32,
        target_turns: f32,
        speed: f32,
        tuck: f32,
        finishing: bool,
    },
    /// Idle sleep: tuck feet completely away and puff into an ultra-round mochi ball.
    Sleep,
    /// Volume key interaction: happy chirp hop + musical note / `CHIRP!`.
    Chirp {
        timer: f32,
        duration: f32,
        loud: bool,
    },
    /// System busy/loading: curious rhythmic head-tilt perch bounce.
    Loading,
}

/// 3D pose of one sparrow wing (left or right).
#[derive(Clone, Copy, Debug, Default)]
pub struct WingPose {
    /// `-1.0` for left wing, `+1.0` for right wing.
    pub side: f32,
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub tip: Vec3,
    /// 4 splayed primary feather tips (used when `spread > 0.2`).
    pub primaries: [Vec3; 4],
    /// `0.0` = neatly folded against puff body, `1.0` = spread wide for rapid flapping.
    pub spread: f32,
    /// Instantaneous wing beat angle in radians (`+` upstroke, `-` downstroke).
    pub flap_angle: f32,
}

/// 3D pose of one dainty orange-ochre stick leg with tiny forked toes.
#[derive(Clone, Copy, Debug, Default)]
pub struct FootPose {
    pub hip: Vec3,
    pub ankle: Vec3,
    pub foot: Vec3,
    /// 3 forward-fanned toes + 1 rear hallux toe.
    pub toes: [Vec3; 4],
    /// `0.0` = completely tucked inside mochi puff belly, `1.0` = fully extended.
    pub visibility: f32,
    /// `0.0..=1.0` ground contact strength for subtle contact AO shadow.
    pub contact: f32,
}

/// Complete 3D evaluated pose ready for 2.5D SDF die-cut sticker rendering.
#[derive(Clone, Debug)]
pub struct SparrowPose {
    /// Active "球球啾" songbird variant.
    pub variant: SparrowVariant,

    /// Main plump body center in world coordinates.
    pub body_center: Vec3,
    /// Rump/lower-belly metaball center & radius.
    pub rump_pos: Vec3,
    pub rump_r: f32,
    /// Main chest/torso metaball center & radius.
    pub chest_pos: Vec3,
    pub chest_r: f32,
    /// Head dome center & ellipsoid radii.
    pub head_pos: Vec3,
    pub head_rx: f32,
    pub head_ry: f32,

    /// Orientation angles (body + relative head) for exact 3D plumage, eye, and beak projection.
    pub body_yaw: f32,
    /// Body pitch + tumble roll around local Z axis (`< 0` dips forward/down, `> 0` tilts up).
    pub body_pitch: f32,
    pub body_roll: f32,
    pub head_yaw_rel: f32,
    pub head_pitch_rel: f32,
    pub head_roll_rel: f32,

    /// Squash & stretch factors `(sx, sy, sz)` applied to body spheres.
    pub squash: Vec3,
    /// `0.0..=1.0` mochi puff-ball sleep roundness blend.
    pub puff_blend: f32,
    /// `0.0..=1.0` whole-ball roll tuck blend.
    pub roll_blend: f32,
    /// Airborne hop/hover height above perched baseline (`>= 0`).
    pub airborne_y: f32,

    /// Golden-ochre short triangular beak vertices in world space.
    pub beak_base: Vec3,
    pub beak_upper_tip: Vec3,
    pub beak_lower_tip: Vec3,
    /// `0.0..=1.0` beak open amount (chirping).
    pub beak_open: f32,

    /// Perky upturned short tail: base, mid, and 3 slightly fanned feather tips.
    pub tail_base: Vec3,
    pub tail_mid: Vec3,
    pub tail_tips: [Vec3; 3],

    /// Left and right short wings.
    pub wings: [WingPose; 2],
    /// Left and right dainty stick legs with forked toes.
    pub feet: [FootPose; 2],

    /// Face expression and gaze offset.
    pub eye_mode: SparrowEyeMode,
    pub eye_look: Vec2,

    /// Comic/expressive FX channels.
    pub fx_phase: f32,
    /// Floating Zzz intensity during mochi puff-ball sleep (`0..=1`).
    pub fx_zzz: f32,
    /// Wing-beat motion arc intensity during rapid flapping (`0..=1`).
    pub fx_wing_arcs: f32,
    /// Peck tap/crumb sparks: `(world_impact_pos, alpha, spark_seed)`.
    pub fx_peck_spark: Option<(Vec3, f32, f32)>,
    /// Ball-roll circular speed lines intensity (`0..=1`) and spin direction (`±1`).
    pub fx_roll_lines: f32,
    pub fx_roll_dir: f32,
    /// Chirp speech bubble: `(alpha, loud)`.
    pub fx_chirp: Option<(f32, bool)>,
    /// Loading curiosity indicator (`0..=1`).
    pub fx_loading: f32,

    /// Ground shadow attenuation multiplier (shrinks/softens when hopping or gliding).
    pub shadow_fade: f32,
}

impl CompanionSpecies for SparrowController {
    fn kind(&self) -> SpeciesKind {
        SpeciesKind::Sparrow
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
        SparrowController::is_sleeping(self)
    }

    fn on_mouse_move(&mut self, pos: Vec2) {
        SparrowController::on_mouse_move(self, pos);
    }

    fn on_left_down(&mut self) {
        SparrowController::on_left_down(self);
    }

    fn on_left_up(&mut self) {
        SparrowController::on_left_up(self);
    }

    fn on_click(&mut self, side: PawSide) {
        SparrowController::on_click(self, side);
    }

    fn on_wheel(&mut self, delta: i32) {
        SparrowController::on_wheel(self, delta);
    }

    fn on_volume_key(&mut self, loud: bool) {
        SparrowController::on_volume_key(self, loud);
    }

    fn set_system_loading(&mut self, loading: bool) {
        SparrowController::set_system_loading(self, loading);
    }

    fn take_sound_cue(&mut self) -> Option<SoundCue> {
        self.pending_sound.take()
    }

    fn update(&mut self, dt: f32) {
        SparrowController::update(self, dt);
    }

    fn render(&self, pixmap: &mut Pixmap) {
        let pose = self.evaluate_pose();
        render_sparrow(pixmap, &pose, self.scale, self.show_bones);
    }

    fn render_cursor_dot(&self, size: u32) -> Pixmap {
        render_sparrow_cursor_dot_variant(size, self.variant)
    }
}
