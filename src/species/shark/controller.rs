use std::f32::consts::{PI, TAU};

use crate::math::{damp_angle, damp_spring, exp_alpha, lerp, smoothstep, wrap_angle, Vec2, Vec3};
use crate::species::{PawSide, SoundCue};

use super::{
    BiteStyle, SharkCap, SharkEyeMode, SharkRigPose, SharkRipple, SharkState, SharkVariant,
    SHARK_SCALE_DEFAULT,
};

#[derive(Clone, Copy, Debug)]
struct WaterRipple {
    orbit_xz: Vec2,
    dir_xz: Vec2,
    age: f32,
    duration: f32,
}

/// Variant-specific base local spine profile: `(x, y, radius)` from snout (`0`) to caudal base (`7`).
/// Tuned to streamlined hydrodynamic `3.3:1 – 3.6:1` length-to-width proportions with sleek ventral-to-tail taper.
fn spine_profile(variant: SharkVariant) -> ([f32; 8], [f32; 8], [f32; 8]) {
    match variant {
        SharkVariant::Classic => (
            // Iconic deep-bellied Great White torpedo silhouette matching the bottom-left reference:
            // taut sloping dorsal line to conical snout (~58% height), deep muscular mid-torso, lean peduncle!
            [40.6, 26.6, 11.6, -2.4, -15.4, -26.4, -35.0, -41.5],
            [ 2.2,  2.4,  1.6,  0.5,  -0.6,  -1.0,  -0.6,   0.0],
            [1.35,  7.6, 11.4, 11.8,   8.6,   5.2,   2.9,  2.10],
        ),
        SharkVariant::Hammerhead => (
            // Sleek 3.4:1 streamlined body tapering smoothly behind the rounded cephalofoil
            [32.5, 21.8, 10.2, -1.5, -13.4, -24.4, -33.2, -40.2],
            [0.9, 0.5, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0],
            [4.4, 7.9, 10.7, 10.1, 7.7, 5.1, 3.1, 2.0],
        ),
        SharkVariant::WhaleShark => (
            // Broad flat squared-off head tapering gracefully into a long sleek 3.3:1 rear body
            [33.5, 23.0, 10.5, -1.8, -14.2, -25.2, -34.0, -41.2],
            [0.2, 0.2, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0],
            [6.6, 11.0, 12.4, 10.6, 7.8, 5.1, 3.1, 2.0],
        ),
        SharkVariant::Orca => (
            // Bold sleek oceanic Orca body behind a rounded jet-black melon dome (no dolphin beak!)
            [33.0, 22.2, 10.2, -1.5, -13.5, -24.5, -33.2, -40.2],
            [1.0, 1.0, 0.2, -0.1, -0.4, -0.4, -0.2, 0.0],
            [5.6, 10.5, 12.1, 11.3, 8.6, 5.6, 3.4, 2.25],
        ),
    }
}

pub struct SharkController {
    pub pos: Vec2,
    pub vel: Vec2,
    pub cursor: Vec2,
    pub cursor_vel: Vec2,

    pub yaw: f32,
    pub yaw_vel: f32,
    pub pitch: f32,
    pitch_vel: f32,
    /// Dynamic bank roll from turning (separate from barrel roll turns).
    pub bank_roll: f32,
    bank_roll_vel: f32,
    /// Dynamic lateral C-curve bend (fallback for static poses & banking cues).
    pub turn_bend: f32,
    turn_bend_vel: f32,
    /// True world-space 15-node follow-the-leader spine chain (in world XZ units relative to chest node 4).
    /// Eliminates "turning on a dragged platform" by propelling strictly forward along nose heading!
    chain_xz: [Vec2; 15],
    chain_synced: bool,
    /// Scalar forward swimming speed (px/s) along nose heading (`self.yaw`).
    swim_speed: f32,

    pub state: SharkState,
    pub time: f32,
    pub idle_timer: f32,
    wake_accum: f32,

    /// Continuous S-wave traveling phase (radians).
    pub swim_phase: f32,
    /// Smoothed normalized speed (`0.0..=1.0`) scaling S-wave amplitude & frequency.
    pub speed_norm: f32,

    /// Dorsal-fin idle cruise state.
    pub submerge_blend: f32,
    pub cruise_angle: f32,
    pub loading_blend: f32,
    ripples: Vec<WaterRipple>,
    last_ripple_xz: Option<Vec2>,
    fast_ripple_accum: f32,
    fast_ripple_tail_toggle: bool,

    /// Blinking timers.
    blink_timer: f32,
    next_blink: f32,

    /// Input & platform flags.
    left_down: bool,
    pub system_loading: bool,
    pub variant: SharkVariant,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub show_bones: bool,

    pub(super) pending_sound: Option<SoundCue>,
    pending_bite: Option<PawSide>,
    bite_rng: u32,
}

impl SharkController {
    pub fn new(start_pos: Vec2) -> Self {
        Self {
            pos: start_pos.add(Vec2::new(-68.0, -18.0)),
            vel: Vec2::default(),
            cursor: start_pos,
            cursor_vel: Vec2::default(),
            yaw: 0.42,
            yaw_vel: 0.0,
            pitch: 0.0,
            pitch_vel: 0.0,
            bank_roll: 0.0,
            bank_roll_vel: 0.0,
            turn_bend: 0.0,
            turn_bend_vel: 0.0,
            chain_xz: [Vec2::default(); 15],
            chain_synced: false,
            swim_speed: 0.0,
            state: SharkState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            wake_accum: 0.0,
            swim_phase: 0.0,
            speed_norm: 0.0,
            submerge_blend: 0.0,
            cruise_angle: 0.35,
            loading_blend: 0.0,
            ripples: Vec::with_capacity(20),
            last_ripple_xz: None,
            fast_ripple_accum: 0.0,
            fast_ripple_tail_toggle: false,
            blink_timer: 0.0,
            next_blink: 2.9,
            left_down: false,
            system_loading: false,
            variant: SharkVariant::Classic,
            scale: SHARK_SCALE_DEFAULT,
            paused: false,
            show_dot: true,
            show_bones: false,
            pending_sound: None,
            pending_bite: None,
            bite_rng: 1,
        }
    }

    pub fn set_variant(&mut self, variant: SharkVariant) {
        if self.variant != variant {
            self.variant = variant;
            self.chain_synced = false;
        }
    }

    fn screen_per_world(&self) -> f32 {
        let variant_scale = if self.variant == SharkVariant::WhaleShark {
            1.70 / 1.28
        } else {
            1.0
        };
        (self.scale * 1.15 * variant_scale).max(0.25)
    }

    fn init_chain_along_yaw(&mut self, yaw: f32) {
        let (sx, _, _) = spine_profile(self.variant);
        let mut x15 = [0.0_f32; 15];
        for k in 0..8 {
            x15[k * 2] = sx[k];
            if k < 7 {
                x15[k * 2 + 1] = 0.5 * (sx[k] + sx[k + 1]);
            }
        }
        let (sy, cy) = yaw.sin_cos();
        let x4 = x15[4];
        for i in 0..15 {
            let d = x15[i] - x4;
            self.chain_xz[i] = Vec2::new(d * cy, d * sy);
        }
        self.chain_synced = true;
    }

    /// Advances the 15-node world-space follow-the-leader chain from the head (`0`) to the tail (`14`)
    /// using the user-approved "再軟一點" cartilaginous stiffness gradient (`0..3` cohesive torpedo head,
    /// `4..8` supple curving torso, `9..14` whippy tail; ×1.30 extra flex in `FastSwim`).
    /// Sub-steps automatically whenever head travel exceeds `3.0` world units so high-speed `FastSwim`
    /// never pulls the chain straight like a rope!
    fn step_chain(
        &mut self,
        dx_w: f32,
        dz_w: f32,
        prev_yaw: f32,
        head_yaw: f32,
        is_fast: bool,
        is_biting: bool,
        dt: f32,
    ) -> Vec2 {
        if !self.chain_synced {
            self.init_chain_along_yaw(head_yaw);
        }
        let (sx, _, _) = spine_profile(self.variant);
        let mut x15 = [0.0_f32; 15];
        for k in 0..8 {
            x15[k * 2] = sx[k];
            if k < 7 {
                x15[k * 2 + 1] = 0.5 * (sx[k] + sx[k + 1]);
            }
        }

        let total_dist = dx_w.hypot(dz_w);
        // At >1040 px/s FastSwim speeds, passive path curvature (omega / v) flattens out;
        // scale only the internal trail-arclength during active turns so the 15-node spine carves
        // a supple, agile high-speed predatory arc while preserving full desktop translation speed!
        let trail_scale = if is_fast && !is_biting && self.yaw_vel.abs() > 0.4 {
            (320.0 / self.swim_speed.max(320.0)).clamp(0.18, 1.0)
        } else {
            1.0
        };
        let trail_dist = total_dist * trail_scale;
        let n_sub = ((trail_dist / 2.8).ceil() as usize).clamp(1, 8);
        let sub_dt = dt / n_sub as f32;
        let yaw_delta = wrap_angle(head_yaw - prev_yaw);
        let mut total_d_c4 = Vec2::default();

        // User-selected "再軟一點" stiffness profile (walking ~65 deg, FastSwim ~90+ deg!)
        let mult = if is_fast { 1.60 } else { 1.15 };
        let relax = exp_alpha(if is_biting { 18.0 } else if is_fast { 1.2 } else { 2.4 }, sub_dt);

        for s in 1..=n_sub {
            let frac_s = s as f32 / n_sub as f32;
            let sub_yaw = wrap_angle(prev_yaw + yaw_delta * frac_s);
            let old_c4 = self.chain_xz[4];
            if trail_dist > 1e-4 {
                // Follow exact curved arc heading across each sub-step!
                let step_len = trail_dist / n_sub as f32;
                let (sdx, sdz) = if is_biting {
                    (dx_w / n_sub as f32, dz_w / n_sub as f32)
                } else {
                    (sub_yaw.cos() * step_len, sub_yaw.sin() * step_len)
                };
                self.chain_xz[0] = self.chain_xz[0].add(Vec2::new(sdx, sdz));
            }

            let mut prev_dir = wrap_angle(sub_yaw + PI);
            for i in 1..15 {
                let p = self.chain_xz[i - 1];
                let c = self.chain_xz[i];
                let dx = c.x - p.x;
                let dz = c.y - p.y;
                let raw_dir = if dx * dx + dz * dz > 1e-4 {
                    dz.atan2(dx)
                } else {
                    prev_dir
                };
                let mut diff = wrap_angle(raw_dir - prev_dir);
                diff *= 1.0 - relax * if i <= 4 { 0.65 } else { 0.35 };
                let lim = if is_biting {
                    0.045
                } else if i <= 3 {
                    0.055 * mult
                } else if i <= 8 {
                    0.095 * mult
                } else {
                    lerp(0.115, 0.165, (i - 8) as f32 / 6.0) * mult
                };
                let dir = wrap_angle(prev_dir + diff.clamp(-lim, lim));
                let seg_len = (x15[i - 1] - x15[i]).abs();
                self.chain_xz[i] = Vec2::new(p.x + dir.cos() * seg_len, p.y + dir.sin() * seg_len);
                prev_dir = dir;
            }

            let new_c4 = self.chain_xz[4];
            total_d_c4 = total_d_c4.add(new_c4.sub(old_c4));
            for p in &mut self.chain_xz {
                *p = p.sub(new_c4);
            }
        }
        total_d_c4.scale(1.0 / trail_scale)
    }

    pub fn on_mouse_move(&mut self, pos: Vec2) {
        let delta = pos.sub(self.cursor);
        let moved = delta.len();
        self.cursor = pos;
        if moved > 0.2 {
            // Smoothed instantaneous cursor velocity estimate
            self.cursor_vel = self.cursor_vel.lerp(delta.scale(45.0), 0.45);
        }

        if moved > 0.5 && matches!(self.state, SharkState::DorsalCruise) {
            self.wake_accum += moved;
            if self.wake_accum >= 7.0 {
                self.idle_timer = 0.0;
                self.wake_accum = 0.0;
                self.state = SharkState::Idle;
            }
        } else if moved > 2.0 {
            self.idle_timer = 0.0;
        }
    }

    pub fn on_left_down(&mut self) {
        self.left_down = true;
        self.on_click(PawSide::Left);
    }

    pub fn on_left_up(&mut self) {
        self.left_down = false;
    }

    /// Local 3D coordinates of the snapping jaws center at wide-open chomp apex (matching `face.rs`).
    fn apex_mouth_local(&self, lunge_x: f32) -> Vec3 {
        let (sx, sy, _) = spine_profile(self.variant);
        let hx = lerp(sx[0], sx[1], 0.45) + lunge_x;
        let hy = lerp(sy[0] + 1.5, sy[1], 0.45);
        match self.variant {
            SharkVariant::Classic => Vec3::new(hx + 4.9, hy - 4.5, 0.0),
            SharkVariant::Hammerhead => Vec3::new(hx + 5.8, hy - 3.6, 0.0),
            SharkVariant::WhaleShark => Vec3::new(sx[0] + lunge_x + 2.2, sy[0] + 1.5 - 3.2, 0.0),
            SharkVariant::Orca => Vec3::new(hx + 6.0, hy - 4.2, 0.0),
        }
    }

    /// Computes exact `(bite_pos, aim_yaw)` via inverse 2.5D projection so the shark dashes flat
    /// straight toward the cursor (NO jumping!) and clamps its jaws directly onto `self.cursor`!
    fn compute_bite_plan(&self, _style: BiteStyle) -> (Vec2, f32) {
        let float_y = if self.variant == SharkVariant::Classic {
            21.8
        } else {
            18.2
        };
        let variant_scale = if self.variant == SharkVariant::WhaleShark {
            1.70 / 1.28
        } else {
            1.0
        };
        let s_base = self.scale * 1.15 * variant_scale;

        // Visual body center on screen (elevated above floor shadow `self.pos` by `float_y`)
        let body_off = crate::math::project(Vec3::new(0.0, float_y, 0.0), Vec2::default(), s_base);
        let body_screen = self.pos.add(Vec2::new(body_off.x, body_off.y));
        let to_cur_vis = self.cursor.sub(body_screen);
        let aim_yaw = if to_cur_vis.len() > 8.0 {
            to_cur_vis.y.atan2(to_cur_vis.x)
        } else {
            self.yaw
        };

        // Pure flat horizontal dash-and-bite: ZERO jumping (`apex_jump_y = 0.0`), no vertical scale pop!
        let apex_pitch = 0.12_f32;
        let apex_lunge_x = 5.6_f32;

        let mouth_local = self.apex_mouth_local(apex_lunge_x);
        let mouth_world_rel = mouth_local
            .rotate_z(apex_pitch)
            .rotate_y(aim_yaw)
            .add(Vec3::new(0.0, float_y, 0.0));
        let mouth_proj = crate::math::project(mouth_world_rel, Vec2::default(), s_base);
        let exact_bite_pos = self.cursor.sub(Vec2::new(mouth_proj.x, mouth_proj.y));

        // Allow full exact targeting across normal working distances; only cap extreme cross-monitor leaps
        let delta = exact_bite_pos.sub(self.pos);
        let max_dash = 420.0 * self.scale;
        let bite_pos = if delta.len() > max_dash {
            self.pos.add(delta.normalized().scale(max_dash))
        } else {
            exact_bite_pos
        };
        (bite_pos, aim_yaw)
    }

    pub fn on_click(&mut self, side: PawSide) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        if matches!(self.state, SharkState::Bite { .. }) {
            self.pending_bite = Some(side);
            return;
        }
        // Swift continuous flat Dash & Bite directly through the cursor (NO jumping, NO pause!)
        self.bite_rng = self.bite_rng.wrapping_add(1);
        let style = BiteStyle::UpwardLunge;
        let duration = match side {
            PawSide::Both => 0.48,
            _ => 0.44,
        };
        let start_pos = self.pos;
        let (bite_pos, aim_yaw) = self.compute_bite_plan(style);
        self.pending_sound = Some(SoundCue::PawTap);
        self.state = SharkState::Bite {
            timer: 0.0,
            duration,
            side,
            start_pos,
            bite_pos,
            aim_yaw,
            style,
        };
    }

    pub fn on_wheel(&mut self, delta: i32) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        let dir = if delta <= 0 { 1.0 } else { -1.0 };
        let boost = (delta.abs() as f32 / 120.0).clamp(0.75, 2.2);

        match &mut self.state {
            SharkState::BarrelRoll {
                turns,
                target_turns,
                speed,
            } => {
                *speed = (*speed + dir * 0.9 * boost).clamp(-3.2, 3.2);
                if speed.abs() < 1.35 {
                    *speed = dir * 1.35;
                }
                let next_goal = if dir > 0.0 {
                    (*turns + 0.85).ceil().max(*target_turns)
                } else {
                    (*turns - 0.85).floor().min(*target_turns)
                };
                *target_turns = next_goal;
            }
            _ => {
                self.state = SharkState::BarrelRoll {
                    turns: 0.0,
                    target_turns: dir,
                    speed: dir * (1.55 * boost).clamp(1.35, 2.5),
                };
            }
        }
    }

    pub fn on_volume_key(&mut self, loud: bool) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        if loud {
            self.pending_sound = Some(SoundCue::PawTap);
        }
        self.state = SharkState::VolumeChomp {
            timer: 0.0,
            duration: 1.05,
            loud,
        };
    }

    pub fn set_system_loading(&mut self, loading: bool) {
        self.system_loading = loading;
        if loading {
            if matches!(self.state, SharkState::Idle | SharkState::DorsalCruise) {
                self.state = SharkState::Loading;
            }
        } else if matches!(self.state, SharkState::Loading) {
            self.state = SharkState::Idle;
            self.idle_timer = 0.0;
        }
    }

    /// Sharks keep swimming & emitting expanding water ripples during `DorsalCruise`,
    /// so we NEVER throttle down to 20 FPS sleep mode (keeps ripples silky-smooth at 60 FPS!).
    pub fn is_sleeping(&self) -> bool {
        false
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        self.time += dt;
        self.cursor_vel = self.cursor_vel.scale((-10.0 * dt).exp());

        // Advance active action states
        let mut bite_finished = false;
        let mut next_bite_side: Option<PawSide> = None;
        match &mut self.state {
            SharkState::Bite {
                timer,
                duration,
                ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    bite_finished = true;
                    next_bite_side = self.pending_bite.take();
                }
            }
            SharkState::BarrelRoll {
                turns,
                target_turns,
                speed,
            } => {
                let remaining = *target_turns - *turns;
                let dir = if remaining >= 0.0 { 1.0 } else { -1.0 };
                let desired_speed = if remaining.abs() < 0.42 {
                    dir * (0.55 + remaining.abs() * 2.1)
                } else {
                    dir * speed.abs().clamp(1.35, 2.8)
                };
                *speed = lerp(*speed, desired_speed, exp_alpha(8.5, dt));
                let step = *speed * dt;
                if (remaining > 0.0 && step >= remaining)
                    || (remaining < 0.0 && step <= remaining)
                {
                    *turns = *target_turns;
                    self.state = SharkState::Idle;
                } else {
                    *turns += step;
                }
            }
            SharkState::VolumeChomp {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = SharkState::Idle;
                }
            }
            _ => {}
        }

        // Apply queued bite transition cleanly outside the `&mut self.state` borrow
        if bite_finished {
            if let Some(ns) = next_bite_side {
                self.bite_rng = self.bite_rng.wrapping_add(1);
                let style = BiteStyle::UpwardLunge;
                let d = if ns == PawSide::Both { 0.48 } else { 0.44 };
                let sp = self.pos;
                let (bp, ay) = self.compute_bite_plan(style);
                self.pending_sound = Some(SoundCue::PawTap);
                self.state = SharkState::Bite {
                    timer: 0.0,
                    duration: d,
                    side: ns,
                    start_pos: sp,
                    bite_pos: bp,
                    aim_yaw: ay,
                    style,
                };
            } else {
                self.state = SharkState::Idle;
            }
        }

        // Cursor following (TRUE non-holonomic forward thrust + 15-node world trail!),
        // C1 swift no-pause Dash & Bite, and calm DorsalCruise circling.
        let reach = 56.0 * self.scale;
        let s_screen = self.screen_per_world();
        let can_chase = !matches!(
            self.state,
            SharkState::DorsalCruise | SharkState::Loading | SharkState::Bite { .. }
        );

        if let SharkState::Bite {
            timer,
            duration,
            start_pos,
            bite_pos,
            aim_yaw,
            style,
            ..
        } = self.state
        {
            // C1: Swift C1-continuous strike-through Dash & Bite: ZERO jumping, ZERO windup, ZERO stopping pause!
            let u = (timer / duration).clamp(0.0, 1.0);
            let fwd_dir = Vec2::new(aim_yaw.cos(), aim_yaw.sin());
            let apex_u = 0.38_f32;
            let dist_in = bite_pos.sub(start_pos).len();
            let glide_dist = (dist_in * 0.92).clamp(reach * 0.85, reach * 1.45);
            let through_pos = bite_pos.add(fwd_dir.scale(glide_dist));

            let desired_pos = if u < apex_u {
                let t = (u / apex_u).clamp(0.0, 1.0);
                start_pos.lerp(bite_pos, t.powf(1.30))
            } else {
                let t = ((u - apex_u) / (1.0 - apex_u)).clamp(0.0, 1.0);
                let coast = 1.0 - (1.0 - t).powf(2.35);
                bite_pos.lerp(through_pos, coast)
            };
            let prev_pos = self.pos;
            let track_rate = if u < apex_u + 0.12 { 65.0 } else { 30.0 };
            self.pos = self.pos.lerp(desired_pos, exp_alpha(track_rate, dt));
            let moved = self.pos.sub(prev_pos);
            self.vel = moved.scale(1.0 / dt.max(0.008));
            self.swim_speed = self.vel.len();

            let prev_yaw = self.yaw;
            let yaw_omega = if u < apex_u { 20.0 } else { 10.5 };
            damp_angle(&mut self.yaw, &mut self.yaw_vel, aim_yaw, yaw_omega, dt);
            self.step_chain(moved.x / s_screen, moved.y / s_screen, prev_yaw, self.yaw, false, true, dt);
            let _ = style;
        } else if can_chase {
            // Non-holonomic swimmer: head steers around real curved arcs and propels STRICTLY forward
            // along `self.yaw` — ZERO sideways "dragged platform" sliding!
            if !self.chain_synced {
                self.init_chain_along_yaw(self.yaw);
            }
            let prev_yaw = self.yaw;
            let float_y = if self.variant == SharkVariant::Classic { 21.8 } else { 18.2 };
            let sin_e = crate::math::ELEVATION_RAD.sin();
            let cos_e = crate::math::ELEVATION_RAD.cos();
            let body_x = self.pos.x + self.chain_xz[0].x * s_screen * 0.45;
            let body_y = self.pos.y + (self.chain_xz[0].y * sin_e - float_y * cos_e) * s_screen * 0.45;
            let lead = self.cursor.add(self.cursor_vel.scale(0.04));
            let to_lead = lead.sub(Vec2::new(body_x, body_y));
            let dist = to_lead.len();
            let is_fast_now = matches!(self.state, SharkState::FastSwim);

            if dist > reach * 0.90 {
                let target_yaw = to_lead.y.atan2(to_lead.x);
                let ang_err = wrap_angle(target_yaw - self.yaw);
                // Keep spatial turn curvature (`omega / v`) tight even at > 1040 px/s FastSwim speeds!
                let turn_rate = if is_fast_now { 13.5 } else { 6.8 };
                let gain = if is_fast_now { 8.5 } else { 5.4 };
                let desired_yaw_vel = (ang_err * gain).clamp(-turn_rate, turn_rate);
                self.yaw_vel = lerp(self.yaw_vel, desired_yaw_vel, exp_alpha(16.0, dt));
                self.yaw = wrap_angle(self.yaw + self.yaw_vel * dt);

                let mut want_spd = (dist - reach * 0.85) * if dist > 220.0 { 8.0 } else { 5.6 };
                if ang_err.abs() > 0.62 {
                    // Maintain active carving thrust through sharp U-turns (never stops to spin on a dime!),
                    // while staying cleanly > 820 in FastSwim so the shark carves a tight predatory arc!
                    let (min_c, max_c) = if is_fast_now { (860.0, 980.0) } else { (340.0, 620.0) };
                    want_spd = (want_spd * 0.72).clamp(min_c, max_c);
                } else {
                    want_spd = want_spd.clamp(0.0, 1950.0);
                }
                self.swim_speed = lerp(self.swim_speed, want_spd, exp_alpha(9.0, dt));
            } else {
                // Close to cursor: glide smoothly to rest without sliding sideways or spinning in place
                self.swim_speed = lerp(self.swim_speed, 0.0, exp_alpha(7.5, dt));
                self.yaw_vel = lerp(self.yaw_vel, 0.0, exp_alpha(9.0, dt));
                self.yaw = wrap_angle(self.yaw + self.yaw_vel * dt);
            }

            let step_w = (self.swim_speed / s_screen) * dt;
            let d_c4 = self.step_chain(
                self.yaw.cos() * step_w,
                self.yaw.sin() * step_w,
                prev_yaw,
                self.yaw,
                is_fast_now,
                false,
                dt,
            );
            let moved_px = d_c4.scale(s_screen);
            self.pos = self.pos.add(moved_px);
            self.vel = moved_px.scale(1.0 / dt.max(0.008));
        } else {
            self.swim_speed = lerp(self.swim_speed, 0.0, exp_alpha(7.0, dt));
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(7.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
            self.yaw_vel *= (-10.0 * dt).exp();
        }

        let speed = self.swim_speed.max(self.vel.len());

        // Transition between Idle / Swim / FastSwim / DorsalCruise / Loading
        // Uses 2x Cat run speed criteria (`> 1040.0` enter FastSwim, `> 820.0` stay in FastSwim)!
        if matches!(
            self.state,
            SharkState::Idle
                | SharkState::Swim
                | SharkState::FastSwim
                | SharkState::DorsalCruise
                | SharkState::Loading
        ) {
            let moving = match self.state {
                SharkState::Swim | SharkState::FastSwim => speed > 18.0,
                _ => speed > 32.0,
            };

            if moving {
                self.idle_timer = 0.0;
                self.state = match self.state {
                    SharkState::FastSwim if speed > 820.0 => SharkState::FastSwim,
                    SharkState::FastSwim => SharkState::Swim,
                    _ if speed > 1040.0 => SharkState::FastSwim,
                    _ => SharkState::Swim,
                };
            } else if self.system_loading {
                self.state = SharkState::Loading;
            } else {
                self.idle_timer += dt;
                if self.idle_timer >= 1.65 {
                    if !matches!(self.state, SharkState::DorsalCruise) {
                        self.cruise_angle = self.yaw - PI * 0.5;
                        self.wake_accum = 0.0;
                    }
                    self.state = SharkState::DorsalCruise;
                } else {
                    self.state = SharkState::Idle;
                }
            }
        }

        // Advance dorsal-fin circling orbit & loading orbit (keeping 15-bone trail curved along the circle!)
        if matches!(self.state, SharkState::DorsalCruise) {
            let prev_yaw = self.yaw;
            let cruise_omega = 0.88; // calm lazy circle (~7.1s per lap)
            self.cruise_angle = wrap_angle(self.cruise_angle + cruise_omega * dt);
            let tangent_yaw = wrap_angle(self.cruise_angle + PI * 0.5);
            damp_angle(&mut self.yaw, &mut self.yaw_vel, tangent_yaw, 4.5, dt);
            self.step_chain(self.yaw.cos() * 14.0 * dt, self.yaw.sin() * 14.0 * dt, prev_yaw, self.yaw, false, false, dt);
        } else if matches!(self.state, SharkState::Loading) {
            let prev_yaw = self.yaw;
            let load_omega = 2.45;
            self.cruise_angle = wrap_angle(self.cruise_angle + load_omega * dt);
            let tangent_yaw = wrap_angle(self.cruise_angle + PI * 0.5);
            damp_angle(&mut self.yaw, &mut self.yaw_vel, tangent_yaw, 7.5, dt);
            self.step_chain(self.yaw.cos() * 32.0 * dt, self.yaw.sin() * 32.0 * dt, prev_yaw, self.yaw, false, false, dt);
        }

        // Submerge & loading blend factors:
        // Shark dives so ONLY its dorsal fin & tail tip show during BOTH lazy `DorsalCruise` AND high-speed `FastSwim`!
        let is_fast_sprint = matches!(self.state, SharkState::FastSwim);
        let target_submerge = if matches!(self.state, SharkState::DorsalCruise | SharkState::FastSwim) {
            1.0
        } else {
            0.0
        };
        let sub_rate = if is_fast_sprint {
            7.2
        } else if target_submerge > 0.5 {
            2.4
        } else {
            7.5
        };
        self.submerge_blend = lerp(self.submerge_blend, target_submerge, exp_alpha(sub_rate, dt));

        let target_loading = if matches!(self.state, SharkState::Loading) {
            1.0
        } else {
            0.0
        };
        self.loading_blend = lerp(self.loading_blend, target_loading, exp_alpha(6.0, dt));

        // Movement-triggered water ripples during DorsalCruise (idle) & FastSwim (dynamic idle-style splash!):
        // In FastSwim, drift active ripples rearward along a capped visually dynamic trail speed so expanding
        // idle-style aqua rings & droplets stream cleanly behind the slicing dorsal & tail fins without flying off-canvas!
        let trail_dir = if speed > 10.0 {
            self.vel.normalized()
        } else {
            Vec2::new(self.yaw.cos(), self.yaw.sin())
        };
        let fast_trail_speed = (speed * 0.085).clamp(44.0, 78.0);
        for r in &mut self.ripples {
            r.age += dt;
            if is_fast_sprint {
                r.orbit_xz = r.orbit_xz.sub(trail_dir.scale(fast_trail_speed * dt));
            }
        }
        self.ripples.retain(|r| r.age < r.duration);

        if self.submerge_blend > 0.25 {
            if is_fast_sprint {
                // Dynamic idle-style running splash: spawns expanding aqua rings & spray droplets alternating
                // between the slicing dorsal fin & whipping tail fin!
                self.fast_ripple_accum += fast_trail_speed * dt;
                if self.fast_ripple_accum >= 3.2 {
                    self.fast_ripple_accum = 0.0;
                    if self.ripples.len() >= 22 {
                        self.ripples.remove(0);
                    }
                    let spawn_xz = if self.fast_ripple_tail_toggle {
                        // Exact trailing tail fin world XZ along the curved 15-bone trail!
                        self.chain_xz[14]
                    } else {
                        // Exact slicing dorsal fin world XZ along the curved 15-bone trail!
                        self.chain_xz[6]
                    };
                    self.fast_ripple_tail_toggle = !self.fast_ripple_tail_toggle;
                    self.ripples.push(WaterRipple {
                        orbit_xz: spawn_xz,
                        dir_xz: trail_dir,
                        age: 0.0,
                        duration: 0.88,
                    });
                }
            } else {
                self.fast_ripple_accum = 0.0;
                let orbit_r = 15.5 * self.submerge_blend;
                let cur_xz = Vec2::new(
                    self.cruise_angle.cos() * orbit_r,
                    self.cruise_angle.sin() * orbit_r,
                );
                let tangent_dir = Vec2::new(-self.cruise_angle.sin(), self.cruise_angle.cos()).normalized();
                let should_spawn = match self.last_ripple_xz {
                    None => true,
                    Some(prev) => cur_xz.sub(prev).len() >= 4.2,
                };
                if should_spawn {
                    if self.ripples.len() >= 18 {
                        self.ripples.remove(0);
                    }
                    let dir_xz = match self.last_ripple_xz {
                        Some(prev) if cur_xz.sub(prev).len() > 0.5 => cur_xz.sub(prev).normalized(),
                        _ => tangent_dir,
                    };
                    self.ripples.push(WaterRipple {
                        orbit_xz: cur_xz,
                        dir_xz,
                        age: 0.0,
                        duration: 1.15,
                    });
                    self.last_ripple_xz = Some(cur_xz);
                }
            }
        } else {
            self.last_ripple_xz = None;
            self.fast_ripple_accum = 0.0;
        }

        // Normalized swim speed drives S-wave frequency & amplitude
        let raw_speed_norm = if matches!(self.state, SharkState::FastSwim) {
            1.0
        } else if matches!(self.state, SharkState::Loading) {
            0.65
        } else if matches!(self.state, SharkState::DorsalCruise) {
            0.22
        } else {
            (speed / 420.0).clamp(0.0, 1.0)
        };
        self.speed_norm = lerp(self.speed_norm, raw_speed_norm, exp_alpha(7.5, dt));

        // Continuous traveling sinusoidal S-wave phase
        let wave_freq = 3.1 + self.speed_norm * 7.8;
        self.swim_phase = (self.swim_phase + dt * wave_freq) % TAU;

        // Smooth turn-bend indicator (drives pectoral bank tilt & static-snapshot fallback)
        let is_biting = matches!(self.state, SharkState::Bite { .. });
        let bend_gain = if is_fast_sprint { 1.45 } else { 0.92 };
        let bend_clamp = if is_fast_sprint { 2.40 } else { 1.85 };
        let target_turn_bend = if is_biting {
            0.0
        } else {
            (self.yaw_vel * bend_gain).clamp(-bend_clamp, bend_clamp)
        };
        damp_spring(&mut self.turn_bend, &mut self.turn_bend_vel, target_turn_bend, 10.5, dt);

        // Banking into the turn: turning right (+yaw_vel) tilts body & dorsal fin smoothly inward!
        // Keep FastSwim bank moderate (±0.28 rad) so dorsal fin leans dynamically WITHOUT dipping the tail tip underwater!
        let bank_submerge_mul = if is_fast_sprint {
            0.44
        } else {
            1.0 - self.submerge_blend * 0.75
        };
        let target_bank = (self.yaw_vel * 0.26 * (0.40 + self.speed_norm * 0.60))
            .clamp(-0.56, 0.56)
            * bank_submerge_mul;
        damp_spring(&mut self.bank_roll, &mut self.bank_roll_vel, target_bank, 9.0, dt);

        // Subtle pitch nose-up/down when swimming vertically on screen (zeroed during Bite for exact aim!)
        let target_pitch = if is_biting {
            0.0
        } else {
            (-self.vel.y * 0.00055).clamp(-0.22, 0.22) * (1.0 - self.submerge_blend)
        };
        damp_spring(&mut self.pitch, &mut self.pitch_vel, target_pitch, 9.0, dt);

        // Periodic natural blinking
        self.blink_timer += dt;
        if self.blink_timer > self.next_blink + 0.14 {
            self.blink_timer = 0.0;
            let pseudo = ((self.time * 7.31).sin() * 0.5 + 0.5) * 2.4;
            self.next_blink = 2.4 + pseudo;
        }
    }

    pub fn evaluate_pose(&self) -> SharkRigPose {
        let t = self.time;
        let submerge = self.submerge_blend.clamp(0.0, 1.0);

        let mut total_yaw = self.yaw;
        let mut total_pitch = self.pitch;
        let mut total_roll = self.bank_roll;
        let roll_twist = 0.0_f32;
        let mut lunge_x = 0.0_f32;
        let mut jump_y = 0.0_f32;
        let mut mouth_open = 0.0_f32;
        let mut bite_style: Option<BiteStyle> = None;
        let breach_scale = 1.0_f32;
        let mut blush = 0.0_f32;
        let mut bite_spark_alpha = 0.0_f32;
        let mut fx_roll_splash = 0.0_f32;
        let mut fx_roll_dir = 1.0_f32;
        let mut fx_volume_bubble = None;
        let mut extra_wave_boost = 0.0_f32;

        let mut eye_mode = if submerge > 0.85 {
            SharkEyeMode::Sleep
        } else if self.blink_timer > self.next_blink {
            SharkEyeMode::Blink
        } else {
            SharkEyeMode::Open
        };

        let mut barrel_wave: Option<(f32, f32)> = None; // (frac_turn in 0..1, dir)
        let mut extra_roll_flex = 0.0_f32;

        match self.state {
            SharkState::Bite {
                timer,
                duration,
                side,
                style,
                ..
            } => {
                bite_style = Some(style);
                let u = (timer / duration).clamp(0.0, 1.0);
                let side_tilt = match side {
                    PawSide::Left => -0.14,
                    PawSide::Right => 0.14,
                    PawSide::Both => -0.10,
                };
                // Swift continuous flat Dash & Bite: ZERO jumping (`jump_y = 0`), ZERO pause!
                // 0.00..0.38 immediate swift strike with jaws opening wide -> 0.38 CHOMP at peak speed -> smooth glide past!
                let lunge_env = if u < 0.38 {
                    smoothstep(0.0, 0.38, u)
                } else {
                    1.0 - smoothstep(0.38, 0.86, u)
                };
                mouth_open = if u < 0.34 {
                    smoothstep(0.0, 0.24, u)
                } else if u < 0.45 {
                    lerp(1.0, 0.0, smoothstep(0.34, 0.45, u))
                } else {
                    0.0
                };
                lunge_x = lunge_env * 5.6;
                // ZERO vertical jump! Stays cleanly on the horizontal swim plane.
                jump_y = 0.0;
                total_roll += side_tilt * lunge_env;
                total_pitch += lunge_env * 0.12;
                extra_wave_boost = 0.95 * lunge_env;
                blush = 0.65 * smoothstep(0.38, 0.50, u) * (1.0 - smoothstep(0.84, 1.0, u));
                if u > 0.36 && u < 0.72 {
                    bite_spark_alpha = ((u - 0.36) / 0.36 * PI).sin();
                }
                if u > 0.42 && u < 0.90 {
                    eye_mode = SharkEyeMode::Happy;
                }
            }
            SharkState::BarrelRoll {
                turns,
                target_turns,
                speed,
            } => {
                // Fluid head -> body -> tail traveling corkscrew barrel roll (NOT a stiff rotating bar!):
                // Head leads into the spin first, twist wave cascades through chest & dorsal, tail whips around last!
                let dir = if speed >= 0.0 || target_turns >= turns {
                    1.0
                } else {
                    -1.0
                };
                fx_roll_dir = dir;
                let signed_turns = turns * dir;
                let frac_turn = signed_turns.rem_euclid(1.0);
                let rem = (target_turns - turns).abs();
                let roll_env = (frac_turn * PI).sin();
                barrel_wave = Some((frac_turn, dir));
                total_roll = wrap_angle(turns * TAU);
                // Active S-flex body undulation powering the corkscrew roll!
                extra_roll_flex = (frac_turn * TAU).sin() * 0.32 * dir;
                jump_y = roll_env * 5.2 + 2.0;
                extra_wave_boost = 0.65;
                fx_roll_splash = (0.35 + 0.65 * roll_env).min(1.0);
                blush = 0.55;
                if rem > 0.12 {
                    eye_mode = SharkEyeMode::Happy;
                }
            }
            SharkState::VolumeChomp {
                timer,
                duration,
                loud,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.14, u) * (1.0 - smoothstep(0.76, 1.0, u));
                let chatter = 0.82 + 0.18 * (t * 22.0).sin();
                mouth_open = env * chatter * if loud { 0.96 } else { 0.52 };
                jump_y = env * 2.4;
                total_pitch += env * 0.14;
                blush = env * 0.60;
                fx_volume_bubble = Some((env, loud));
                if loud && env > 0.30 {
                    eye_mode = SharkEyeMode::Happy;
                }
            }
            _ => {}
        }

        // Orbit offset for DorsalCruise and Loading (NEVER circle during straight-line high-speed FastSwim!)
        let is_fast_sprint = matches!(self.state, SharkState::FastSwim);
        let orbit_radius = if self.loading_blend > 0.05 {
            13.5 * self.loading_blend
        } else if !is_fast_sprint {
            15.5 * submerge
        } else {
            0.0
        };
        let orbit_x = self.cruise_angle.cos() * orbit_radius;
        let orbit_z = self.cruise_angle.sin() * orbit_radius;
        if submerge > 0.05
            && !is_fast_sprint
            && !matches!(self.state, SharkState::Bite { .. } | SharkState::BarrelRoll { .. })
        {
            // Keep shark heading gracefully aligned with its circling orbit
            let target_circle_yaw = wrap_angle(self.cruise_angle + PI * 0.5);
            let diff = wrap_angle(target_circle_yaw - total_yaw);
            total_yaw = wrap_angle(total_yaw + diff * submerge * 0.25);
        }

        // Hover height: normal float at y = 18.2, settling smoothly down to y = 3.8 when dorsal-cruising
        // Gentle nose-down pitch (-0.11 rad) during DorsalCruise keeps snout completely submerged while
        // the iconic dorsal fin and upper caudal fin tip slice cleanly above the concentric water ripples!
        total_pitch -= submerge * 0.11;
        let hover_bob = (t * 2.5).sin() * 1.15 * (1.0 - submerge * 0.65);
        let float_y = if self.variant == SharkVariant::Classic { 21.8 } else { 18.2 };
        let sub_y = if self.variant == SharkVariant::Classic { 2.6 } else { 3.8 };
        let base_y = lerp(float_y, sub_y, submerge) + hover_bob + jump_y;
        let water_y = 16.9_f32;

        // 15-joint articulated cartilaginous shark spine:
        // Combines stateful follow-the-leader per-joint heading lag (`spine_yaws[0..15]`) + supple C-curve
        // elasticity + traveling S-wave propulsion so walking AND especially running (`FastSwim`) turns
        // carve fluid, kink-free serpentine arcs!
        let (spine_x, spine_y, spine_r) = spine_profile(self.variant);
        let mut x15 = [0.0_f32; 15];
        let mut y15 = [0.0_f32; 15];
        let mut r15 = [0.0_f32; 15];
        for k in 0..8 {
            x15[k * 2] = spine_x[k];
            y15[k * 2] = spine_y[k];
            r15[k * 2] = spine_r[k];
            if k < 7 {
                x15[k * 2 + 1] = 0.5 * (spine_x[k] + spine_x[k + 1]);
                y15[k * 2 + 1] = 0.5 * (spine_y[k] + spine_y[k + 1]);
                r15[k * 2 + 1] = 0.5 * (spine_r[k] + spine_r[k + 1]);
            }
        }

        // In FastSwim, keep full wave & bend energy (do NOT damp by submerge!) so dorsal & tail whip dynamically!
        let wave_sub_mul = if is_fast_sprint {
            1.18
        } else {
            1.0 - submerge * 0.35
        };
        let bend_sub_mul = if is_fast_sprint {
            1.28
        } else {
            1.0 - submerge * 0.25
        };
        let wave_amp = (2.6 + (self.speed_norm + extra_wave_boost).min(1.35) * 5.8) * wave_sub_mul;
        let bend_eff = (self.turn_bend + extra_roll_flex) * bend_sub_mul;

        let mut local_15 = [Vec3::default(); 15];
        let mut bone_ang = [0.0_f32; 15];

        if self.chain_synced {
            // TRUE world-space 15-node follow-the-leader trail + perpendicular sinusoidal swimming S-wave!
            // Un-rotated cleanly into local shark frame so 22° 2.5D camera, BarrelRoll & Pitch work 100% natively!
            let (sy, cy) = total_yaw.sin_cos();
            let mut world_waved = [Vec2::default(); 15];
            for i in 0..15_usize {
                let prev = self.chain_xz[i.saturating_sub(1)];
                let next = self.chain_xz[(i + 1).min(14)];
                let tx = prev.x - next.x;
                let tz = prev.y - next.y;
                let tl = tx.hypot(tz).max(1e-4);
                let nx = -tz / tl;
                let nz = tx / tl;
                let frac = i as f32 / 14.0;
                let phase = self.swim_phase - (i as f32 * 0.44);
                let w = phase.sin() * wave_amp * (0.12 + frac * frac * 1.10);
                world_waved[i] = Vec2::new(self.chain_xz[i].x + nx * w, self.chain_xz[i].y + nz * w);
            }
            for i in 0..15 {
                let wx = world_waved[i].x;
                let wz = world_waved[i].y;
                // Un-rotate by `-total_yaw` (exact inverse of `Vec3::rotate_y(total_yaw)`)
                let lx = wx * cy + wz * sy + x15[4] + lunge_x;
                let lz = -wx * sy + wz * cy;
                let ny = y15[i] + if i == 0 { mouth_open * 1.5 } else if i == 1 { mouth_open * 0.75 } else { 0.0 };
                local_15[i] = Vec3::new(lx, ny, lz);
            }
            for i in 0..15_usize {
                let prev = local_15[i.saturating_sub(1)];
                let next = local_15[(i + 1).min(14)];
                let dx = prev.x - next.x;
                let dz = prev.z - next.z;
                bone_ang[i] = if dx * dx + dz * dz > 1e-4 {
                    dz.atan2(dx)
                } else {
                    0.0
                };
            }
        } else {
            // Static snapshot fallback when a test sets `yaw` / `turn_bend` directly without stepping `update()`
            let max_curve = if is_fast_sprint { 2.05 } else { 1.55 };
            for i in 0..15 {
                let frac = i as f32 / 14.0;
                let phase = self.swim_phase - (i as f32 * 0.5) * 0.64;
                let wave_ang = phase.sin() * (wave_amp * 0.044) * (0.14 + frac * frac * 1.25);
                let centered_frac = frac - 0.22;
                let elastic_ang = -bend_eff * centered_frac * (0.65 + frac * 0.95) * 1.05;
                bone_ang[i] = (elastic_ang + wave_ang).clamp(-max_curve, max_curve);
            }
            local_15[0] = Vec3::new(0.0, y15[0] + mouth_open * 1.5, 0.0);
            for i in 1..15 {
                let ds = (x15[i - 1] - x15[i]).abs();
                let seg_ang = 0.5 * (bone_ang[i - 1] + bone_ang[i]);
                let prev = local_15[i - 1];
                let ny = y15[i] + if i == 1 { mouth_open * 0.75 } else { 0.0 };
                local_15[i] = Vec3::new(
                    prev.x - seg_ang.cos() * ds,
                    ny,
                    prev.z - seg_ang.sin() * ds,
                );
            }
            let phase4 = self.swim_phase - 2.0 * 0.64;
            let z4 = phase4.sin() * wave_amp * 0.22 - bend_eff * 1.8;
            let shift_x = (x15[4] + lunge_x) - local_15[4].x;
            let shift_z = z4 - local_15[4].z;
            for p in &mut local_15 {
                p.x += shift_x;
                p.z += shift_z;
            }
        }

        // Extract the 8 landmark nodes & lateral wave offsets for markings, face & tests
        let mut local_spine = [Vec3::default(); 8];
        let mut spine_wave_z = [0.0_f32; 8];
        for k in 0..8 {
            local_spine[k] = local_15[k * 2];
            spine_wave_z[k] = local_15[k * 2].z;
        }

        // Per-node progressive roll: during BarrelRoll, a true staggered wave rotates head -> pectorals -> dorsal -> tail!
        let mut spine_rolls = [total_roll; 8];
        let mut rolls_15 = [total_roll; 15];
        if let Some((frac_turn, dir)) = barrel_wave {
            // Head (frac=0) rolls across [0.00..0.66], body across [0.17..0.83], tail (frac=1) across [0.34..1.00]!
            for i in 0..15 {
                let frac = i as f32 / 14.0;
                let local_u = ((frac_turn - frac * 0.34) / 0.66).clamp(0.0, 1.0);
                let eased_u = smoothstep(0.0, 1.0, local_u);
                rolls_15[i] = wrap_angle(eased_u * TAU * dir + self.bank_roll);
            }
            for k in 0..8 {
                spine_rolls[k] = rolls_15[k * 2];
            }
            total_roll = spine_rolls[0];
        } else {
            for i in 0..15 {
                let frac = i as f32 / 14.0;
                rolls_15[i] = wrap_angle(total_roll - roll_twist * frac.powf(1.15));
            }
            for k in 0..8 {
                spine_rolls[k] = rolls_15[k * 2];
            }
        }

        // Helper to transform a local shark point into world 3D space at a given longitudinal roll angle
        let to_world_roll = |p: Vec3, node_roll: f32| -> Vec3 {
            let r = p
                .rotate_x(node_roll)
                .rotate_z(total_pitch)
                .rotate_y(total_yaw);
            Vec3::new(r.x + orbit_x, r.y + base_y, r.z + orbit_z)
        };
        let to_world = |p: Vec3| -> Vec3 { to_world_roll(p, spine_rolls[0]) };

        let mut spine_smooth = [Vec3::default(); 15];
        for i in 0..15 {
            spine_smooth[i] = to_world_roll(local_15[i], rolls_15[i]);
        }
        let mut spine = [Vec3::default(); 8];
        for k in 0..8 {
            spine[k] = spine_smooth[k * 2];
        }

        // Articulated head yaw follows the flexible curved snout direction cleanly!
        let head_wave_yaw = (local_spine[0].z - local_spine[1].z)
            .atan2((local_spine[0].x - local_spine[1].x).max(2.0))
            .clamp(-0.62, 0.62);
        let head_yaw = wrap_angle(total_yaw + head_wave_yaw);

        // Variant-specific head capsules (hammerhead cephalofoil, whale-shark broad snout, bite lower jaw)
        let mut head_caps: Vec<SharkCap> = Vec::with_capacity(6);
        let mut hammer: Option<([Vec3; 5], [f32; 5])> = None;

        let s0 = local_spine[0];
        let s1 = local_spine[1];
        let (h_sin, h_cos) = head_wave_yaw.sin_cos();
        let head_offset = |dx: f32, dy: f32, dz: f32| -> Vec3 {
            Vec3::new(
                s0.x + dx * h_cos - dz * h_sin,
                s0.y + dy,
                s0.z + dx * h_sin + dz * h_cos,
            )
        };

        match self.variant {
            SharkVariant::Hammerhead => {
                // Cute rounded cartoon T-shaped cephalofoil (Images #5 & #7) protruding cleanly left & right!
                let h_local = [
                    head_offset(-1.6, 0.3, -20.2), // left rounded hammer tip (eye perch)
                    head_offset(1.5, 0.4, -10.6),  // left mid bar
                    head_offset(2.6, 0.4, 0.0),    // front smooth scalloped bridge
                    head_offset(1.5, 0.4, 10.6),   // right mid bar
                    head_offset(-1.6, 0.3, 20.2),  // right rounded hammer tip (eye perch)
                ];
                let h_radii = [5.25, 4.45, 4.70, 4.45, 5.25];
                let mut h_world = [Vec3::default(); 5];
                for i in 0..5 {
                    h_world[i] = to_world(h_local[i]);
                }
                for i in 0..4 {
                    head_caps.push(SharkCap {
                        a: h_world[i],
                        ra: h_radii[i],
                        b: h_world[i + 1],
                        rb: h_radii[i + 1],
                    });
                }
                head_caps.push(SharkCap {
                    a: spine[0],
                    ra: spine_r[0],
                    b: h_world[2],
                    rb: h_radii[2],
                });
                hammer = Some((h_world, h_radii));
            }
            SharkVariant::WhaleShark => {
                // Iconic wide, blunt, flat-squared broad rectangular Whale Shark snout/head (Image #9!)
                let corner_l = to_world(head_offset(0.6, -0.2, -10.6));
                let corner_r = to_world(head_offset(0.6, -0.2, 10.6));
                let brow_l = to_world(head_offset(-3.0, 0.6, -10.2));
                let brow_r = to_world(head_offset(-3.0, 0.6, 10.2));
                let cheek_l = to_world(Vec3::new(s1.x + 1.2, s1.y - 0.1, s1.z - 8.8));
                let cheek_r = to_world(Vec3::new(s1.x + 1.2, s1.y - 0.1, s1.z + 8.8));
                // Broad flat rectangular front mouth bar
                head_caps.push(SharkCap {
                    a: corner_l,
                    ra: 5.5,
                    b: corner_r,
                    rb: 5.5,
                });
                // Squared-off left & right head cheeks flowing smoothly into the wide gill torso
                head_caps.push(SharkCap {
                    a: corner_l,
                    ra: 5.4,
                    b: brow_l,
                    rb: 6.4,
                });
                head_caps.push(SharkCap {
                    a: corner_r,
                    ra: 5.4,
                    b: brow_r,
                    rb: 6.4,
                });
                head_caps.push(SharkCap {
                    a: brow_l,
                    ra: 6.4,
                    b: cheek_l,
                    rb: 8.6,
                });
                head_caps.push(SharkCap {
                    a: brow_r,
                    ra: 6.4,
                    b: cheek_r,
                    rb: 8.6,
                });
            }
            SharkVariant::Classic => {
                // Bottom-left Great White silhouette anatomy, articulated along curved front joints (`local_15[0..4]`):
                // 1. Taut sloping dorsal brow segmented at `local_15[2]` so it bends smoothly on sharp turns!
                let brow_back = to_world_roll(
                    Vec3::new(local_spine[2].x + 0.8, local_spine[2].y + 5.0, local_spine[2].z),
                    spine_rolls[2],
                );
                let brow_mid = to_world_roll(
                    Vec3::new(local_spine[1].x, local_spine[1].y + 3.0, local_spine[1].z),
                    spine_rolls[1],
                );
                let brow_tip = to_world(head_offset(-0.4, 0.35, 0.0));
                head_caps.push(SharkCap { a: brow_back, ra: 6.2, b: brow_mid, rb: 4.1 });
                head_caps.push(SharkCap { a: brow_mid, ra: 4.1, b: brow_tip, rb: 1.25 });
                // 2. Full rounded lower jaw & throat tucked smoothly behind overhanging snout
                let jaw_back = to_world_roll(
                    Vec3::new(local_spine[2].x + 0.5, local_spine[2].y - 4.6, local_spine[2].z),
                    spine_rolls[2],
                );
                let jaw_front_l = s1.lerp(s0, 0.32);
                let jaw_front = to_world(Vec3::new(jaw_front_l.x, s1.y - 2.2, jaw_front_l.z));
                head_caps.push(SharkCap {
                    a: jaw_back,
                    ra: 7.8,
                    b: jaw_front,
                    rb: 3.55,
                });
                // 3. Vertically-deep elliptical ventral belly keel (`spine[1..=4]`) so side/3/4 profile has the
                //    heavy convex Great White belly while front/top views stay sleek & streamlined!
                let b2 = to_world_roll(
                    Vec3::new(local_spine[2].x, local_spine[2].y - 4.8, local_spine[2].z),
                    spine_rolls[2],
                );
                let b3 = to_world_roll(
                    Vec3::new(local_spine[3].x - 0.8, local_spine[3].y - 4.6, local_spine[3].z),
                    spine_rolls[3],
                );
                let b4 = to_world_roll(
                    Vec3::new(local_spine[4].x - 0.8, local_spine[4].y - 2.4, local_spine[4].z),
                    spine_rolls[4],
                );
                head_caps.push(SharkCap { a: b2, ra: 8.2, b: b3, rb: 8.0 });
                head_caps.push(SharkCap { a: b3, ra: 7.8, b: b4, rb: 4.6 });
            }
            SharkVariant::Orca => {
                // Sculpted bold rounded jet-black Orca melon dome + smooth blunt chin (no dolphin beak!)
                let melon_back = to_world(Vec3::new(s1.x - 4.8, s1.y + 2.6, s1.z));
                let melon_front = to_world(head_offset(-1.8, 2.4, 0.0));
                head_caps.push(SharkCap {
                    a: melon_back,
                    ra: 9.0,
                    b: melon_front,
                    rb: 6.0,
                });
                let chin_back = to_world(Vec3::new(s1.x - 4.5, s1.y - 2.8, s1.z));
                let chin_front = to_world(head_offset(1.0, -2.0, 0.0));
                head_caps.push(SharkCap {
                    a: chin_back,
                    ra: 8.2,
                    b: chin_front,
                    rb: 4.1,
                });
            }
        }

        // Articulated wide lower-jaw capsules when biting wide open so wide shark jaws & teeth never clip!
        if mouth_open > 0.18 {
            let jaw_ext = (mouth_open - 0.18) / 0.82;
            let jaw_root = to_world(Vec3::new(s1.x - 1.2, s1.y - 3.3, s1.z));
            let jaw_tip_x = match self.variant {
                SharkVariant::WhaleShark => s0.x + 0.6,
                SharkVariant::Hammerhead => s1.x + 5.6,
                _ => s1.x + 6.0,
            };
            let jaw_tip = to_world(Vec3::new(
                jaw_tip_x,
                s1.y - 4.6 - jaw_ext * 3.2,
                lerp(s1.z, s0.z, 0.48),
            ));
            head_caps.push(SharkCap {
                a: jaw_root,
                ra: 6.8,
                b: jaw_tip,
                rb: 4.3 + jaw_ext * 0.7,
            });
            // Transverse jaw-hinge bar supporting the wide real-shark mouth corners cleanly inside body_mask
            let hinge_hw = match self.variant {
                SharkVariant::WhaleShark => 8.4,
                SharkVariant::Classic => 6.4,
                _ => 5.6,
            };
            let hinge_x = match self.variant {
                SharkVariant::WhaleShark => s0.x - 1.6,
                SharkVariant::Classic => s1.x - 2.6,
                _ => s1.x - 0.6,
            };
            let hinge_y = s1.y - 3.8 - jaw_ext * 1.4;
            head_caps.push(SharkCap {
                a: to_world(Vec3::new(hinge_x, hinge_y, s1.z - hinge_hw)),
                ra: 3.4 + jaw_ext * 0.6,
                b: to_world(Vec3::new(hinge_x, hinge_y, s1.z + hinge_hw)),
                rb: 3.4 + jaw_ext * 0.6,
            });
        }

        // Iconic curved triangular dorsal fin rooted at spine[3] (variant-tailored silhouette!)
        let s3 = local_spine[3];
        let dorsal_sway = spine_wave_z[3] * 0.25 - self.turn_bend * 2.2;
        let (dorsal_local, dorsal_radii) = match self.variant {
            SharkVariant::Orca => (
                // Taller dramatic jet-black Orca dorsal fin
                [
                    Vec3::new(s3.x + 7.2, s3.y + 9.6, s3.z),
                    Vec3::new(s3.x + 2.2, s3.y + 21.4, s3.z + dorsal_sway * 0.55),
                    Vec3::new(s3.x - 3.8, s3.y + 31.2, s3.z + dorsal_sway),
                    Vec3::new(s3.x - 2.6, s3.y + 18.8, s3.z + dorsal_sway * 0.50),
                    Vec3::new(s3.x - 5.6, s3.y + 9.4, s3.z),
                ],
                [5.1, 4.1, 2.2, 3.1, 4.5],
            ),
            SharkVariant::Hammerhead => (
                // Tall, sleek sickle hammerhead dorsal fin (Images #5 & #6)
                [
                    Vec3::new(s3.x + 6.8, s3.y + 9.2, s3.z),
                    Vec3::new(s3.x + 1.4, s3.y + 20.6, s3.z + dorsal_sway * 0.55),
                    Vec3::new(s3.x - 6.0, s3.y + 29.2, s3.z + dorsal_sway),
                    Vec3::new(s3.x - 2.6, s3.y + 17.6, s3.z + dorsal_sway * 0.50),
                    Vec3::new(s3.x - 4.8, s3.y + 9.0, s3.z),
                ],
                [4.6, 3.6, 1.75, 2.6, 4.0],
            ),
            SharkVariant::WhaleShark => (
                // Slightly broader, gentler rounded whale-shark dorsal fin
                [
                    Vec3::new(s3.x + 6.2, s3.y + 9.8, s3.z),
                    Vec3::new(s3.x + 0.8, s3.y + 17.6, s3.z + dorsal_sway * 0.55),
                    Vec3::new(s3.x - 5.8, s3.y + 23.4, s3.z + dorsal_sway),
                    Vec3::new(s3.x - 3.4, s3.y + 15.8, s3.z + dorsal_sway * 0.50),
                    Vec3::new(s3.x - 6.0, s3.y + 9.4, s3.z),
                ],
                [5.0, 4.1, 2.4, 3.1, 4.5],
            ),
            SharkVariant::Classic => {
                // Broad, proud Great White triangular dorsal fin rooted over the deepest mid-chest (`s2..s3`),
                // straighter leading edge, slightly rounded apex, and crisp concave trailing scoop!
                let sd = local_spine[2].lerp(local_spine[3], 0.68);
                (
                    [
                        Vec3::new(sd.x + 11.2, sd.y + 9.8, sd.z),
                        Vec3::new(sd.x + 2.2, sd.y + 22.8, sd.z + dorsal_sway * 0.55),
                        Vec3::new(sd.x - 6.6, sd.y + 33.4, sd.z + dorsal_sway),
                        Vec3::new(sd.x - 4.2, sd.y + 17.6, sd.z + dorsal_sway * 0.50),
                        Vec3::new(sd.x - 9.4, sd.y + 9.2, sd.z),
                    ],
                    [5.4, 4.1, 2.0, 2.9, 4.4],
                )
            }
        };
        // Rotate dorsal fin cleanly tangent to the local flexed spine bone (`bone_ang[6]`) so it carves
        // smoothly around tight walking & FastSwim turns instead of staying stiffly aligned to body yaw!
        let d_ang = bone_ang[6];
        let (dsin, dcos) = d_ang.sin_cos();
        let d_pivot = if self.variant == SharkVariant::Classic {
            local_spine[2].lerp(local_spine[3], 0.68)
        } else {
            s3
        };
        let mut dorsal = [Vec3::default(); 5];
        for i in 0..5 {
            let dx = dorsal_local[i].x - d_pivot.x;
            let dy = dorsal_local[i].y - d_pivot.y;
            let dz = dorsal_local[i].z - d_pivot.z;
            let rot_p = Vec3::new(
                d_pivot.x + dx * dcos - dz * dsin,
                d_pivot.y + dy,
                d_pivot.z + dx * dsin + dz * dcos,
            );
            dorsal[i] = to_world_roll(rot_p, spine_rolls[3]);
        }

        // Swept pectoral fins rooted at spine[2], automatically banking when turning
        let s2 = local_spine[2];
        let paddle = (self.swim_phase - 0.8).sin() * (1.2 + self.speed_norm * 1.6);
        let bank_tilt = self.turn_bend * 5.2;

        let (pec_span, pec_radii) = match self.variant {
            SharkVariant::Orca => (21.6_f32, [4.8, 4.5, 3.1, 3.8]), // iconic rounded Orca paddle flippers
            SharkVariant::WhaleShark => (24.4_f32, [5.0, 4.1, 2.3, 3.9]), // sleek downward-angled Whale Shark wing fins (no far-fin back poke!)
            SharkVariant::Classic => (24.5_f32, [5.0, 4.0, 1.85, 3.8]), // steep downward Great White twin-V pectoral blades!
            _ => (23.6_f32, [4.2, 3.3, 1.85, 3.2]),
        };

        let build_pec = |side: f32| -> [Vec3; 4] {
            let sweep_x = -self.speed_norm * 2.2;
            let r2 = spine_rolls[2];
            if self.variant == SharkVariant::Classic {
                // Steep downward-angled Great White pectoral wings (70–80° drop) forming the iconic twin-V under the chest!
                let tip_y = -24.4 + side * bank_tilt + paddle * side * 0.75;
                let mid_y = -15.4 + side * bank_tilt * 0.55 + paddle * side * 0.35;
                [
                    to_world_roll(Vec3::new(s2.x + 5.8, s2.y - 7.6, s2.z + side * 7.8), r2),
                    to_world_roll(Vec3::new(s2.x - 1.2 + sweep_x * 0.4, s2.y + mid_y, s2.z + side * (pec_span * 0.64)), r2),
                    to_world_roll(Vec3::new(s2.x - 8.2 + sweep_x, s2.y + tip_y, s2.z + side * pec_span), r2),
                    to_world_roll(Vec3::new(s2.x - 6.2, s2.y - 8.0, s2.z + side * 7.4), r2),
                ]
            } else if self.variant == SharkVariant::WhaleShark {
                // Downward-cambered Whale Shark pectoral wings so far-side fin tucks cleanly behind body in side views!
                let tip_y = -12.6 + side * bank_tilt * 0.8 + paddle * side * 0.65;
                let mid_y = -8.4 + side * bank_tilt * 0.45 + paddle * side * 0.35;
                [
                    to_world_roll(Vec3::new(s2.x + 2.2, s2.y - 4.8, s2.z + side * 9.0), r2),
                    to_world_roll(Vec3::new(s2.x - 4.2 + sweep_x * 0.5, s2.y + mid_y, s2.z + side * (pec_span * 0.70)), r2),
                    to_world_roll(Vec3::new(s2.x - 10.6 + sweep_x, s2.y + tip_y, s2.z + side * pec_span), r2),
                    to_world_roll(Vec3::new(s2.x - 6.2, s2.y - 5.2, s2.z + side * 8.6), r2),
                ]
            } else {
                let tip_y = -7.8 + side * bank_tilt + paddle * side * 0.7;
                let mid_y = -6.0 + side * bank_tilt * 0.55 + paddle * side * 0.35;
                [
                    to_world_roll(Vec3::new(s2.x + 2.2, s2.y - 3.8, s2.z + side * 9.0), r2),
                    to_world_roll(Vec3::new(s2.x - 4.4 + sweep_x * 0.5, s2.y + mid_y, s2.z + side * (pec_span * 0.73)), r2),
                    to_world_roll(Vec3::new(s2.x - 11.4 + sweep_x, s2.y + tip_y, s2.z + side * pec_span), r2),
                    to_world_roll(Vec3::new(s2.x - 6.2, s2.y - 4.4, s2.z + side * 8.6), r2),
                ]
            }
        };
        let pec_l = build_pec(-1.0);
        let pec_r = build_pec(1.0);

        // Small cute pelvic fins rooted at spine[5] (Orcas lack pelvic fins, keep minimal ventral taper)
        let s5 = local_spine[5];
        let build_pelvic = |side: f32| -> [Vec3; 2] {
            let r5 = spine_rolls[5];
            if self.variant == SharkVariant::Orca {
                [
                    to_world_roll(Vec3::new(s5.x, s5.y - 1.5, s5.z + side * 2.2), r5),
                    to_world_roll(Vec3::new(s5.x - 1.6, s5.y - 2.0, s5.z + side * 3.2), r5),
                ]
            } else if self.variant == SharkVariant::Classic {
                // Compact sleek pelvic fins tucked cleanly under the rear belly between pectorals & anal fin
                let sp = local_spine[4].lerp(s5, 0.30);
                [
                    to_world_roll(Vec3::new(sp.x + 1.0, sp.y - 5.2, sp.z + side * 3.4), r5),
                    to_world_roll(Vec3::new(sp.x - 5.2, sp.y - 10.0 + side * bank_tilt * 0.25, sp.z + side * 7.6), r5),
                ]
            } else {
                [
                    to_world_roll(Vec3::new(s5.x + 1.0, s5.y - 3.0, s5.z + side * 4.2), r5),
                    to_world_roll(Vec3::new(s5.x - 4.8, s5.y - 5.2 + side * bank_tilt * 0.25, s5.z + side * 9.0), r5),
                ]
            }
        };
        let pelvic_l = build_pelvic(-1.0);
        let pelvic_r = build_pelvic(1.0);
        let pelvic_radii = if self.variant == SharkVariant::Orca {
            [1.6, 1.0]
        } else if self.variant == SharkVariant::Classic {
            [2.1, 1.05]
        } else {
            [2.4, 1.35]
        };

        // Asymmetric lunate crescent caudal fin rooted at spine[7]
        // Hammerhead features the iconic ULTRA-LONG sweeping upper caudal tail lobe (Image #6)!
        let s6 = local_spine[6];
        let s7 = local_spine[7];
        let tail_slope_z = (s7.z - s6.z).clamp(-14.0, 14.0);
        let tail_whip = tail_slope_z * 1.65 + (self.swim_phase - 5.1).sin() * (2.2 + self.speed_norm * 3.0);
        // Rotate caudal fin cleanly along the flexed tail peduncle heading (`bone_ang[14]`) so turning curves stay fluid!
        let tail_ang = bone_ang[14].clamp(-1.85, 1.85);
        let (ts, tc) = tail_ang.sin_cos();
        let tail_pt = |dx: f32, dy: f32, dz: f32| -> Vec3 {
            // dx is negative (pointing rearward along tail); rotate (dx, dz) by +tail_ang in local XZ plane!
            Vec3::new(
                s7.x + dx * tc - dz * ts,
                s7.y + dy,
                s7.z + dx * ts + dz * tc,
            )
        };

        let (upper_mid_x, upper_mid_y, upper_tip_x, upper_tip_y, lower_x, lower_y, caudal_radii) =
            match self.variant {
                SharkVariant::Hammerhead => (
                    -8.8_f32,
                    12.0_f32,
                    -24.2_f32,
                    25.6_f32, // dramatic sweeping Hammerhead heterocercal whip tail
                    -7.8_f32,
                    -8.2_f32,
                    [2.6, 2.8, 1.15, 2.2, 1.15, 1.9],
                ),
                SharkVariant::WhaleShark => (
                    -8.2_f32,
                    11.0_f32,
                    -21.8_f32,
                    23.6_f32, // pronounced oceanic heterocercal upper caudal lobe
                    -9.4_f32,
                    -10.2_f32,
                    [2.6, 2.9, 1.25, 2.4, 1.25, 2.0],
                ),
                SharkVariant::Orca => (
                    -5.8_f32,
                    7.4_f32,
                    -15.4_f32,
                    16.8_f32,
                    -12.2_f32,
                    -12.6_f32,
                    [2.8, 3.1, 1.45, 2.5, 1.40, 2.1],
                ),
                SharkVariant::Classic => (
                    -9.4_f32,
                    13.6_f32,
                    -25.2_f32,
                    26.8_f32, // bold broad Great White upper lunate lobe (bottom-left silhouette!)
                    -16.8_f32,
                    -22.2_f32, // deep symmetrical-crescent lower lobe reaching near pectoral depth!
                    [3.2, 3.6, 1.35, 3.2, 1.35, 2.4],
                ),
            };

        let (lower_mid_x, lower_mid_y, notch_x) = if self.variant == SharkVariant::Classic {
            (-6.2_f32, -9.6_f32, -7.0_f32)
        } else {
            (-4.2_f32, -4.6_f32, -5.4_f32)
        };

        let caudal_local = [
            s7,
            tail_pt(upper_mid_x, upper_mid_y, tail_whip * 0.32),
            tail_pt(upper_tip_x, upper_tip_y, tail_whip * 0.72),
            tail_pt(lower_mid_x, lower_mid_y, tail_whip * 0.28),
            tail_pt(lower_x, lower_y, tail_whip * 0.56),
            tail_pt(notch_x, 0.6, tail_whip * 0.24),
        ];
        let mut caudal = [Vec3::default(); 6];
        for i in 0..6 {
            caudal[i] = to_world_roll(caudal_local[i], spine_rolls[7]);
        }

        // Eye look direction toward cursor
        let to_cur = self.cursor.sub(self.pos);
        let eye_look = if to_cur.len() > 8.0 {
            let ang_diff = wrap_angle(to_cur.y.atan2(to_cur.x) - head_yaw);
            Vec2::new(
                (ang_diff * 0.8).clamp(-1.0, 1.0),
                (to_cur.y / 220.0).clamp(-0.6, 0.6),
            )
        } else {
            Vec2::default()
        };

        // Bite comic spark world position anchored directly on the snapping jaws (lands right on cursor!)
        let fx_bite_spark = if bite_spark_alpha > 0.04 {
            let mouth_c = self.apex_mouth_local(lunge_x);
            let spark_local = Vec3::new(mouth_c.x, mouth_c.y, local_spine[0].z);
            Some((to_world(spark_local), bite_spark_alpha))
        } else {
            None
        };

        // Shadow gently softens when hopping during barrel roll
        let shadow_scale = (1.0 - jump_y * 0.028).clamp(0.68, 1.05);

        let ripples: Vec<SharkRipple> = self
            .ripples
            .iter()
            .map(|r| {
                let progress = (r.age / r.duration).clamp(0.0, 1.0);
                let fade = (progress / 0.14).min(1.0) * (1.0 - progress).powf(1.2);
                SharkRipple {
                    world_xz: r.orbit_xz,
                    dir_xz: r.dir_xz,
                    progress,
                    alpha: fade * (0.35 + 0.65 * submerge),
                }
            })
            .collect();

        SharkRigPose {
            variant: self.variant,
            head_caps,
            hammer,
            spine,
            spine_radii: spine_r,
            spine_smooth,
            spine_smooth_radii: r15,
            spine_wave_z,
            dorsal,
            dorsal_radii,
            pec_l,
            pec_r,
            pec_radii,
            pelvic_l,
            pelvic_r,
            pelvic_radii,
            caudal,
            caudal_radii,
            yaw: total_yaw,
            pitch: total_pitch,
            roll: total_roll,
            spine_rolls,
            head_yaw,
            head_pitch: total_pitch,
            eye_mode,
            eye_look,
            mouth_open,
            bite_style,
            breach_scale,
            blush,
            submerge,
            is_fast_swim: is_fast_sprint,
            water_y,
            ripple_center: Vec3::new(orbit_x, 0.0, orbit_z),
            ripples,
            fx_phase: t,
            fx_bite_spark,
            fx_roll_splash,
            fx_roll_dir,
            fx_volume_bubble,
            fx_loading: self.loading_blend,
            shadow_scale,
        }
    }
}
