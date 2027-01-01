use std::f32::consts::{PI, TAU};

use crate::math::{damp_angle, damp_spring, exp_alpha, lerp, smoothstep, wrap_angle, Vec2, Vec3};
use crate::species::{PawSide, SoundCue};

use super::pose::spine_profile;
use super::{BiteStyle, SharkState, SharkVariant, SHARK_SCALE_DEFAULT};

/// Converts a 2D screen-space direction `(dx, dy)` into the exact 3D world `yaw`
/// whose 22° isometric projection points strictly parallel to `(dx, dy)` (eliminates 24°–27° crab-slide!).
#[inline]
fn screen_dir_to_world_yaw(v: Vec2) -> f32 {
    let inv_sin_e = 1.0 / crate::math::ELEVATION_RAD.sin();
    (v.y * inv_sin_e).atan2(v.x)
}

/// Projects a 3D world heading `yaw` onto the 2D screen plane, returning `(unit_screen_dir, depth_speed_mul)`
/// so screen translation ALWAYS matches the projected 3D nose, dorsal fin, and bow-wave tangent.
#[inline]
fn world_yaw_to_screen_step(yaw: f32) -> (Vec2, f32) {
    let sin_e = crate::math::ELEVATION_RAD.sin();
    let (sy, cy) = yaw.sin_cos();
    let proj = Vec2::new(cy, sy * sin_e);
    let len = proj.len().max(1e-4);
    let unit = proj.scale(1.0 / len);
    let depth_speed_mul = lerp(0.76, 1.0, cy.abs());
    (unit, depth_speed_mul)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct WaterRipple {
    /// Pinned desktop world position (px, same coordinate space as `self.pos`) so wake stays fixed in water!
    pub(super) world_pos: Vec2,
    pub(super) dir_xz: Vec2,
    pub(super) age: f32,
    pub(super) duration: f32,
    pub(super) seed: u32,
    pub(super) turn_bias: f32,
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
    pub(super) chain_xz: [Vec2; 15],
    pub(super) chain_synced: bool,
    /// Scalar forward swimming speed (px/s) along nose heading (`self.yaw`).
    swim_speed: f32,
    /// Signed lateral arc bias (`-1..+1`) armed during `FastSwim` to carve a graceful half-loop finish.
    sprint_finish_arc: f32,

    pub state: SharkState,
    pub time: f32,
    pub idle_timer: f32,
    wake_accum: f32,

    /// Continuous S-wave traveling phase (radians).
    pub swim_phase: f32,
    /// Smoothed normalized speed (`0.0..=1.0`) scaling S-wave amplitude & frequency.
    pub speed_norm: f32,

    /// Dorsal-fin idle cruise state (organic random meandering within ~2 body lengths!).
    pub submerge_blend: f32,
    pub cruise_angle: f32,
    cruise_center: Vec2,
    cruise_dir: f32,
    patrol_target: Vec2,
    patrol_timer: f32,
    patrol_rng: u32,
    pub loading_blend: f32,
    pub(super) ripples: Vec<WaterRipple>,
    last_ripple_pos: Option<Vec2>,
    fast_ripple_accum: f32,
    fast_ripple_tail_toggle: bool,
    ripple_rng: u32,
    next_ripple_dist: f32,

    /// Blinking timers.
    pub(super) blink_timer: f32,
    pub(super) next_blink: f32,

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
            sprint_finish_arc: 0.0,
            state: SharkState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            wake_accum: 0.0,
            swim_phase: 0.0,
            speed_norm: 0.0,
            submerge_blend: 0.0,
            cruise_angle: 0.35,
            cruise_center: start_pos.add(Vec2::new(-68.0, -18.0)),
            cruise_dir: 1.0,
            patrol_target: start_pos,
            patrol_timer: 0.0,
            patrol_rng: 0x6D2B_79F5,
            loading_blend: 0.0,
            ripples: Vec::with_capacity(28),
            last_ripple_pos: None,
            fast_ripple_accum: 0.0,
            fast_ripple_tail_toggle: false,
            ripple_rng: 0x9E37_79B9,
            next_ripple_dist: 20.0,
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

    fn next_patrol_f32(&mut self) -> f32 {
        let mut x = self.patrol_rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.patrol_rng = if x == 0 { 0xA3C5_9AC3 } else { x };
        (self.patrol_rng & 0x00FF_FFFF) as f32 / 16_777_215.0
    }

    fn next_ripple_u32(&mut self) -> u32 {
        let mut x = self.ripple_rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.ripple_rng = if x == 0 { 0x9E37_79B9 } else { x };
        self.ripple_rng
    }

    fn next_ripple_f32(&mut self) -> f32 {
        (self.next_ripple_u32() & 0x00FF_FFFF) as f32 / 16_777_215.0
    }

    fn pick_next_patrol_target(&mut self) {
        // Flip turn direction organically so idle cruising weaves left & right S-curves / figure-8s
        // instead of marching around a fixed clockwise circle!
        self.cruise_dir = -self.cruise_dir;
        let mag = lerp(0.75, 1.65, self.next_patrol_f32());
        // Store target turn omega in `patrol_target.x` and leg duration (1.2..2.2s) in `patrol_target.y`
        self.patrol_target = Vec2::new(self.cruise_dir * mag, lerp(1.2, 2.2, self.next_patrol_f32()));
        self.patrol_timer = 0.0;
    }

    pub(super) fn screen_per_world(&self) -> f32 {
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
        // Scale internal trail arclength during FastSwim turns so the 15-node spine carves a deep,
        // supple predatory curve (~75°–95°) instead of pulling taut like a straight rope!
        let trail_scale = if is_fast && !is_biting && self.yaw_vel.abs() > 0.35 {
            (190.0 / self.swim_speed.max(190.0)).clamp(0.14, 1.0)
        } else {
            1.0
        };
        let trail_dist = total_dist * trail_scale;
        let n_sub = ((trail_dist / 2.8).ceil() as usize).clamp(1, 10);
        let sub_dt = dt / n_sub as f32;
        let yaw_delta = wrap_angle(head_yaw - prev_yaw);

        let is_cruising = matches!(self.state, SharkState::DorsalCruise);
        // User-selected "再軟一點" stiffness profile (walking ~65 deg, cruising ~75 deg, FastSwim ~90+ deg!)
        let mult = if is_fast {
            1.60
        } else if is_cruising {
            1.38
        } else {
            1.15
        };
        let relax = exp_alpha(
            if is_biting {
                18.0
            } else if is_fast {
                1.2
            } else if is_cruising {
                1.45
            } else {
                2.4
            },
            sub_dt,
        );

        for s in 1..=n_sub {
            let frac_s = s as f32 / n_sub as f32;
            let sub_yaw = wrap_angle(prev_yaw + yaw_delta * frac_s);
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
            for p in &mut self.chain_xz {
                *p = p.sub(new_c4);
            }
        }
        Vec2::new(dx_w, dz_w)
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

            // Arm a graceful predatory half-loop finish arc whenever sprinting at high speed;
            // decay cleanly back to 0 once slowed down so normal slow Swim stays direct.
            if is_fast_now || self.swim_speed > 860.0 {
                let side = if self.sprint_finish_arc.abs() > 0.25 {
                    self.sprint_finish_arc.signum()
                } else if self.yaw_vel < -0.15 {
                    -1.0
                } else {
                    1.0
                };
                self.sprint_finish_arc = lerp(self.sprint_finish_arc, side, exp_alpha(6.0, dt));
            } else if self.swim_speed < 280.0 || dist <= reach * 0.95 {
                self.sprint_finish_arc = lerp(self.sprint_finish_arc, 0.0, exp_alpha(5.5, dt));
            }

            if dist > reach * 0.90 {
                // Option B: during sprint deceleration (`dist < 240 px`), bias the approach target smoothly
                // to one side so the shark carves a sleek half-loop arc around the cursor and surfaces gently!
                let mut aim_vec = to_lead;
                if self.sprint_finish_arc.abs() > 0.08 && dist < 245.0 && self.swim_speed > 260.0 {
                    let dir_to = to_lead.normalized();
                    let perp = Vec2::new(-dir_to.y, dir_to.x);
                    let enter_w = smoothstep(245.0, 120.0, dist);
                    let exit_w = smoothstep(reach * 0.92, reach * 1.65, dist);
                    let spd_w = ((self.swim_speed - 260.0) / 720.0).clamp(0.0, 1.0);
                    let arc_lat = 74.0 * self.scale * enter_w * exit_w * spd_w * self.sprint_finish_arc;
                    aim_vec = to_lead.add(perp.scale(arc_lat));
                }

                let target_yaw = screen_dir_to_world_yaw(aim_vec);
                let ang_err = wrap_angle(target_yaw - self.yaw);
                // Readable athletic cornering: decelerate smoothly into tight apexes, carve a visible 3D arc,
                // then surge out cleanly once aligned — eliminates 773°/s "whipped image" sliding!
                let turn_rate = if is_fast_now { 9.8 } else { 6.8 };
                let gain = if is_fast_now { 7.2 } else { 5.5 };
                let desired_yaw_vel = (ang_err * gain).clamp(-turn_rate, turn_rate);
                self.yaw_vel = lerp(self.yaw_vel, desired_yaw_vel, exp_alpha(13.5, dt));
                self.yaw = wrap_angle(self.yaw + self.yaw_vel * dt);

                let turn_sharp = smoothstep(0.35, 1.85, ang_err.abs());
                let mut want_spd = (dist - reach * 0.85) * if dist > 220.0 { 8.0 } else { 5.2 };
                if turn_sharp > 0.01 {
                    // Decelerate into tight apex turns so the shark visibly carves its curved body around,
                    // tapering smoothly to rest near the cursor (`dist < 220 px`) with ZERO oscillation!
                    let near_taper = smoothstep(reach * 0.95, 220.0, dist);
                    let (min_c, max_c) = if is_fast_now {
                        (560.0 * near_taper, lerp(1120.0, 740.0, turn_sharp))
                    } else {
                        (260.0 * near_taper, lerp(620.0, 440.0, turn_sharp))
                    };
                    let corner_scale = lerp(1.0, 0.44, turn_sharp);
                    want_spd = (want_spd * corner_scale).clamp(min_c, max_c);
                } else {
                    want_spd = want_spd.clamp(0.0, 1950.0);
                }
                self.swim_speed = lerp(self.swim_speed, want_spd, exp_alpha(9.2, dt));
            } else {
                // Close to cursor: glide smoothly to rest along its final curve without spinning in place
                self.swim_speed = lerp(self.swim_speed, 0.0, exp_alpha(6.5, dt));
                self.yaw_vel = lerp(self.yaw_vel, 0.0, exp_alpha(7.5, dt));
                self.yaw = wrap_angle(self.yaw + self.yaw_vel * dt);
            }

            // Tail-beat synchronized Burst-and-Glide propulsion (2 surges per full stroke cycle!)
            // Moves strictly along the 22° projected screen tangent of `self.yaw` (0° crab-slide!)
            let tail_pulse = if self.swim_speed > 80.0 {
                1.0 + 0.17 * (self.swim_phase * 2.0).sin() * self.speed_norm
            } else {
                1.0
            };
            let (screen_fwd, depth_mul) = world_yaw_to_screen_step(self.yaw);
            let thrust_spd = self.swim_speed * tail_pulse * depth_mul;
            let step_px = screen_fwd.scale(thrust_spd * dt);
            let chain_step = (self.swim_speed * tail_pulse * dt) / s_screen;
            let _ = self.step_chain(
                self.yaw.cos() * chain_step,
                self.yaw.sin() * chain_step,
                prev_yaw,
                self.yaw,
                is_fast_now,
                false,
                dt,
            );
            self.pos = self.pos.add(step_px);
            self.vel = step_px.scale(1.0 / dt.max(0.008));
        } else if !matches!(self.state, SharkState::DorsalCruise) {
            self.swim_speed = lerp(self.swim_speed, 0.0, exp_alpha(7.0, dt));
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(7.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
            self.yaw_vel *= (-10.0 * dt).exp();
        }

        let speed = self.swim_speed.max(self.vel.len());

        // Transition between Idle / Swim / FastSwim / DorsalCruise / Loading
        // Uses 2x Cat run speed criteria (`> 1040.0` enter FastSwim, `> 820.0` stay in FastSwim)!
        // Note: `DorsalCruise` patrols actively on its own and only exits on user input (`wake_accum`/click/wheel).
        if matches!(
            self.state,
            SharkState::Idle
                | SharkState::Swim
                | SharkState::FastSwim
                | SharkState::Loading
        ) {
            let moving = match self.state {
                SharkState::Swim | SharkState::FastSwim => speed > 18.0,
                _ => speed > 32.0,
            };

            if moving {
                self.idle_timer = 0.0;
                self.state = match self.state {
                    SharkState::FastSwim
                        if speed > 820.0 || (speed > 540.0 && self.yaw_vel.abs() > 2.2) =>
                    {
                        SharkState::FastSwim
                    }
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
                        self.cruise_center = self.pos;
                        self.cruise_dir = if self.yaw_vel < -0.1 { -1.0 } else { 1.0 };
                        // Stir RNG with current time/pos so every idle session explores a fresh organic path
                        let salt = (self.time * 1000.0) as u32 ^ (self.pos.x as u32).wrapping_mul(2654435761);
                        self.patrol_rng ^= salt | 1;
                        self.pick_next_patrol_target();
                        self.wake_accum = 0.0;
                    }
                    self.state = SharkState::DorsalCruise;
                } else {
                    self.state = SharkState::Idle;
                }
            }
        }

        // Advance organic random-meandering DorsalCruise within ~2 body lengths!
        // Alternates left & right curving arcs with tail-beat Burst-and-Glide speed pulses (ZERO robotic circle or 平移!).
        if matches!(self.state, SharkState::DorsalCruise) {
            if !self.chain_synced {
                self.init_chain_along_yaw(self.yaw);
            }
            let prev_yaw = self.yaw;
            let patrol_r = (88.0 * self.scale).clamp(62.0, 150.0);
            self.patrol_timer += dt;

            let leg_dur = self.patrol_target.y.clamp(1.0, 2.5);
            if self.patrol_timer >= leg_dur {
                self.pick_next_patrol_target();
            }

            // Inside the ~2-body-length patrol zone (or whenever heading back inward): freely weave left & right!
            // Near the outer boundary AND heading outward: smoothly curve back across the arena!
            let wander_omega = self.patrol_target.x + (self.time * 1.4).sin() * 0.20;
            let to_center = self.cruise_center.sub(self.pos);
            let dist_c = to_center.len();
            let (fwd, _) = world_yaw_to_screen_step(self.yaw);
            let outward_dot = if dist_c > 1.0 {
                -(fwd.x * to_center.x + fwd.y * to_center.y) / dist_c
            } else {
                -1.0
            };
            let outward_w = smoothstep(-0.25, 0.35, outward_dot);
            let edge_w = smoothstep(patrol_r * 0.68, patrol_r * 1.02, dist_c) * outward_w;
            let desired_omega = if edge_w > 0.01 {
                let in_ang = screen_dir_to_world_yaw(to_center);
                let in_err = wrap_angle(in_ang - self.yaw);
                let home_omega = (in_err * 3.4).clamp(-2.8, 2.8);
                lerp(wander_omega, home_omega, edge_w)
            } else {
                wander_omega
            };
            self.yaw_vel = lerp(self.yaw_vel, desired_omega.clamp(-2.6, 2.6), exp_alpha(4.5, dt));
            self.yaw = wrap_angle(self.yaw + self.yaw_vel * dt);
            self.cruise_angle = wrap_angle(self.yaw - PI * 0.5);

            // Organic Burst-and-Glide patrol speed: lazy sweeping tail kick -> smooth coasting glide -> next curve!
            let turn_slow = 1.0 - (self.yaw_vel.abs() / 2.6).clamp(0.0, 1.0) * 0.28;
            let glide_rhythm = 0.88 + 0.36 * (self.time * 1.85).sin() + 0.16 * (self.swim_phase * 2.0).sin();
            let base_patrol = (patrol_r * 1.02).clamp(74.0, 118.0) * (0.45 + 0.55 * self.submerge_blend);
            let want_patrol_spd = (base_patrol * turn_slow * glide_rhythm).clamp(34.0, 145.0);
            self.swim_speed = lerp(self.swim_speed, want_patrol_spd, exp_alpha(9.5, dt));

            let (screen_fwd, depth_mul) = world_yaw_to_screen_step(self.yaw);
            let step_px = screen_fwd.scale(self.swim_speed * depth_mul * dt);
            let chain_step = (self.swim_speed * dt) / s_screen;
            let _ = self.step_chain(
                self.yaw.cos() * chain_step,
                self.yaw.sin() * chain_step,
                prev_yaw,
                self.yaw,
                false,
                false,
                dt,
            );
            self.pos = self.pos.add(step_px);
            // Hard safety leash (1.22 * patrol_r) guarantees the shark stays strictly within ~2 body lengths!
            let off_c = self.pos.sub(self.cruise_center);
            let max_r = patrol_r * 1.22;
            if off_c.len() > max_r {
                self.pos = self.cruise_center.add(off_c.normalized().scale(max_r));
            }
            self.vel = step_px.scale(1.0 / dt.max(0.008));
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

        // True World-Space Wake Trail: every foam/spray ripple is pinned at its exact desktop `world_pos`
        // and uses the 3D world heading `(cos(yaw), sin(yaw))` so spray fans align 100% with 3D motion!
        let sin_e = crate::math::ELEVATION_RAD.sin();
        let inv_sin_e = 1.0 / sin_e.max(0.1);
        let trail_dir = if self.vel.len() > 10.0 {
            Vec2::new(self.vel.x, self.vel.y * inv_sin_e).normalized()
        } else {
            Vec2::new(self.yaw.cos(), self.yaw.sin())
        };
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.duration);

        if self.submerge_blend > 0.25 {
            if is_fast_sprint {
                // Spawn crisp pinned desktop sea-spray plumes with randomized spacing (`15..28 px`)
                // and independent seeds so spray breaks up organically instead of forming parallel rails.
                self.fast_ripple_accum += self.vel.len() * dt;
                if self.fast_ripple_accum >= self.next_ripple_dist.clamp(14.0, 29.0) {
                    self.fast_ripple_accum = 0.0;
                    self.next_ripple_dist = lerp(15.0, 28.0, self.next_ripple_f32());
                    if self.ripples.len() >= 18 {
                        self.ripples.remove(0);
                    }
                    let fin_xz = if self.fast_ripple_tail_toggle {
                        self.chain_xz[14]
                    } else {
                        self.chain_xz[6]
                    };
                    self.fast_ripple_tail_toggle = !self.fast_ripple_tail_toggle;
                    let spawn_pos = self.pos.add(Vec2::new(
                        fin_xz.x * s_screen,
                        fin_xz.y * sin_e * s_screen,
                    ));
                    let seed = self.next_ripple_u32();
                    let duration = lerp(0.28, 0.42, self.next_ripple_f32());
                    let turn_bias = (self.yaw_vel / 5.0).clamp(-1.0, 1.0);
                    self.ripples.push(WaterRipple {
                        world_pos: spawn_pos,
                        dir_xz: trail_dir,
                        age: 0.0,
                        duration,
                        seed,
                        turn_bias,
                    });
                }
            } else {
                self.fast_ripple_accum = 0.0;
                let fin_xz = self.chain_xz[6];
                let cur_pos = self.pos.add(Vec2::new(
                    fin_xz.x * s_screen,
                    fin_xz.y * sin_e * s_screen,
                ));
                let spacing = self.next_ripple_dist.clamp(18.0, 32.0);
                let should_spawn = match self.last_ripple_pos {
                    None => true,
                    Some(prev) => cur_pos.sub(prev).len() >= spacing,
                };
                if should_spawn {
                    self.next_ripple_dist = lerp(18.0, 32.0, self.next_ripple_f32());
                    if self.ripples.len() >= 10 {
                        self.ripples.remove(0);
                    }
                    let dir_xz = match self.last_ripple_pos {
                        Some(prev) if cur_pos.sub(prev).len() > 0.5 => {
                            let d = cur_pos.sub(prev);
                            Vec2::new(d.x, d.y * inv_sin_e).normalized()
                        }
                        _ => trail_dir,
                    };
                    let seed = self.next_ripple_u32();
                    let duration = lerp(0.72, 1.08, self.next_ripple_f32());
                    let turn_bias = (self.yaw_vel / 2.2).clamp(-1.0, 1.0);
                    self.ripples.push(WaterRipple {
                        world_pos: cur_pos,
                        dir_xz,
                        age: 0.0,
                        duration,
                        seed,
                        turn_bias,
                    });
                    self.last_ripple_pos = Some(cur_pos);
                }
            }
        } else {
            self.last_ripple_pos = None;
            self.fast_ripple_accum = 0.0;
        }

        // Normalized swim speed drives S-wave frequency & amplitude
        // Keep DorsalCruise lively (0.58) so the tail & submerged body actively undulate while cruising (no rigid 平移!)
        let raw_speed_norm = if matches!(self.state, SharkState::FastSwim) {
            1.0
        } else if matches!(self.state, SharkState::Loading) {
            0.65
        } else if matches!(self.state, SharkState::DorsalCruise) {
            0.58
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

        // Full 3D Hydrofoil Banking into turns:
        // - FastSwim: bold 35°–47° (±0.82 rad) dorsal-fin inward lean
        // - DorsalCruise: expressive ±28° (±0.50 rad) lean into random left/right curves so it visibly swims, not slides!
        let target_bank = if is_fast_sprint {
            (self.yaw_vel * 0.24).clamp(-0.82, 0.82)
        } else if matches!(self.state, SharkState::DorsalCruise) {
            (self.yaw_vel * 0.28).clamp(-0.50, 0.50)
        } else {
            let bank_submerge_mul = 1.0 - self.submerge_blend * 0.45;
            (self.yaw_vel * 0.26 * (0.40 + self.speed_norm * 0.60)).clamp(-0.56, 0.56)
                * bank_submerge_mul
        };
        damp_spring(&mut self.bank_roll, &mut self.bank_roll_vel, target_bank, 9.5, dt);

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
}
