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
    /// Dynamic lateral C-curve bend into turns.
    pub turn_bend: f32,
    turn_bend_vel: f32,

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
            state: SharkState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            wake_accum: 0.0,
            swim_phase: 0.0,
            speed_norm: 0.0,
            submerge_blend: 0.0,
            cruise_angle: 0.35,
            loading_blend: 0.0,
            ripples: Vec::with_capacity(12),
            last_ripple_xz: None,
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
        self.variant = variant;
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

    fn compute_bite_target(&self) -> Vec2 {
        let to_cur = self.cursor.sub(self.pos);
        let dist = to_cur.len();
        let dir = if dist > 1.0 {
            to_cur.scale(1.0 / dist)
        } else {
            Vec2::new(self.yaw.cos(), self.yaw.sin())
        };
        // Position shark center so its snapping snout/jaws land RIGHT ON TOP of the cursor dot!
        let snout_offset = 24.0 * self.scale;
        let desired_travel = (dist - snout_offset).clamp(18.0 * self.scale, 165.0 * self.scale);
        self.pos.add(dir.scale(desired_travel))
    }

    pub fn on_click(&mut self, side: PawSide) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        if matches!(self.state, SharkState::Bite { .. }) {
            self.pending_bite = Some(side);
            return;
        }
        // 75% Plan A (`UpwardLunge`) vs 25% Plan B (`JawsBreach` surprise vertical poster breach!)
        self.bite_rng = self.bite_rng.wrapping_add(1);
        let mix = (self.bite_rng.wrapping_mul(2_654_435_761)) ^ ((self.time * 1000.0) as u32);
        let style = if (mix & 3) == 0 {
            BiteStyle::JawsBreach
        } else {
            BiteStyle::UpwardLunge
        };
        let duration = match style {
            BiteStyle::JawsBreach => 0.86,
            BiteStyle::UpwardLunge => match side {
                PawSide::Both => 0.70,
                _ => 0.66,
            },
        };
        let start_pos = self.pos;
        let bite_pos = if style == BiteStyle::JawsBreach {
            // Breach straight up from directly underneath the cursor!
            self.cursor.add(Vec2::new(0.0, 12.0 * self.scale))
        } else {
            self.compute_bite_target()
        };
        self.pending_sound = Some(SoundCue::PawTap);
        self.state = SharkState::Bite {
            timer: 0.0,
            duration,
            side,
            start_pos,
            bite_pos,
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
                let mix = (self.bite_rng.wrapping_mul(2_654_435_761)) ^ ((self.time * 1000.0) as u32);
                let style = if (mix & 3) == 0 {
                    BiteStyle::JawsBreach
                } else {
                    BiteStyle::UpwardLunge
                };
                let d = match style {
                    BiteStyle::JawsBreach => 0.86,
                    BiteStyle::UpwardLunge => if ns == PawSide::Both { 0.70 } else { 0.66 },
                };
                let sp = self.pos;
                let bp = if style == BiteStyle::JawsBreach {
                    self.cursor.add(Vec2::new(0.0, 12.0 * self.scale))
                } else {
                    self.compute_bite_target()
                };
                self.pending_sound = Some(SoundCue::PawTap);
                self.state = SharkState::Bite {
                    timer: 0.0,
                    duration: d,
                    side: ns,
                    start_pos: sp,
                    bite_pos: bp,
                    style,
                };
            } else {
                self.state = SharkState::Idle;
            }
        }

        // Cursor following, physical Dash & Bite trajectory, & fluid steering
        let reach = 56.0 * self.scale;
        let to_cursor = self.cursor.sub(self.pos);
        let dist_to_cursor = to_cursor.len();
        let can_chase = !matches!(
            self.state,
            SharkState::DorsalCruise | SharkState::Loading | SharkState::Bite { .. }
        );

        if let SharkState::Bite {
            timer,
            duration,
            start_pos,
            bite_pos,
            ..
        } = self.state
        {
            // 4-beat physical Dash & Bite straight onto the cursor!
            let u = (timer / duration).clamp(0.0, 1.0);
            let dash_vec = bite_pos.sub(start_pos);
            let dash_dir = if dash_vec.len() > 1.0 {
                dash_vec.normalized()
            } else {
                Vec2::new(self.yaw.cos(), self.yaw.sin())
            };
            let windup_pos = start_pos.sub(dash_dir.scale(8.5 * self.scale));
            let return_pos = self.cursor.sub(dash_dir.scale(reach * 0.94));
            let desired_pos = if u < 0.16 {
                // Beat 1: Quick spring coil windup
                start_pos.lerp(windup_pos, smoothstep(0.0, 0.16, u))
            } else if u < 0.46 {
                // Beat 2: High-speed hydro-dash straight onto cursor!
                let t = ((u - 0.16) / 0.30).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                windup_pos.lerp(bite_pos, ease)
            } else if u < 0.66 {
                // Beat 3: Snappy CHOMP crunch right on the cursor!
                let t = ((u - 0.46) / 0.20).clamp(0.0, 1.0);
                let kick = (t * PI).sin() * 4.2 * self.scale;
                bite_pos.add(dash_dir.scale(kick))
            } else {
                // Beat 4: Satisfied glide-back to normal cruising reach
                let t = smoothstep(0.66, 1.0, u);
                bite_pos.lerp(return_pos, t)
            };
            let prev_pos = self.pos;
            self.pos = self.pos.lerp(desired_pos, exp_alpha(28.0, dt));
            self.vel = self.pos.sub(prev_pos).scale(1.0 / dt.max(0.008));

            let aim_vec = self.cursor.sub(self.pos);
            if aim_vec.len() > 6.0 && u < 0.68 {
                let desired_yaw = aim_vec.y.atan2(aim_vec.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 20.0, dt);
            } else {
                self.yaw_vel *= (-10.0 * dt).exp();
            }
        } else if can_chase {
            let lead = self.cursor.add(self.cursor_vel.scale(0.055));
            let to_lead = lead.sub(self.pos);
            let dist = to_lead.len();

            if dist > reach * 0.90 {
                let dir = to_lead.normalized();
                let target_pos = lead.sub(dir.scale(reach));
                let follow_rate = if dist > 220.0 { 11.5 } else { 8.2 };
                let desired_vel = target_pos.sub(self.pos).scale(follow_rate);
                self.vel = self.vel.lerp(desired_vel, exp_alpha(12.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                let desired_yaw = to_lead.y.atan2(to_lead.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 13.5, dt);
            } else {
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(8.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                if dist_to_cursor > 10.0 {
                    let desired_yaw = to_cursor.y.atan2(to_cursor.x);
                    let omega = if matches!(self.state, SharkState::Bite { .. }) {
                        16.0
                    } else {
                        7.5
                    };
                    damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, omega, dt);
                } else {
                    self.yaw_vel *= (-10.0 * dt).exp();
                }
            }
        } else {
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(7.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
            self.yaw_vel *= (-10.0 * dt).exp();
        }

        let speed = self.vel.len();

        // Transition between Idle / Swim / DorsalCruise / Loading
        if matches!(
            self.state,
            SharkState::Idle | SharkState::Swim | SharkState::DorsalCruise | SharkState::Loading
        ) {
            let moving = match self.state {
                SharkState::Swim => speed > 18.0,
                _ => speed > 32.0,
            };

            if moving {
                self.idle_timer = 0.0;
                self.state = SharkState::Swim;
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

        // Advance dorsal-fin circling orbit & loading orbit
        if matches!(self.state, SharkState::DorsalCruise) {
            let cruise_omega = 0.88; // calm lazy circle (~7.1s per lap)
            self.cruise_angle = wrap_angle(self.cruise_angle + cruise_omega * dt);
            let tangent_yaw = wrap_angle(self.cruise_angle + PI * 0.5);
            damp_angle(&mut self.yaw, &mut self.yaw_vel, tangent_yaw, 6.0, dt);
        } else if matches!(self.state, SharkState::Loading) {
            let load_omega = 2.45;
            self.cruise_angle = wrap_angle(self.cruise_angle + load_omega * dt);
            let tangent_yaw = wrap_angle(self.cruise_angle + PI * 0.5);
            damp_angle(&mut self.yaw, &mut self.yaw_vel, tangent_yaw, 10.0, dt);
        }

        // Submerge & loading blend factors
        let target_submerge = if matches!(self.state, SharkState::DorsalCruise) {
            1.0
        } else {
            0.0
        };
        let sub_rate = if target_submerge > 0.5 { 2.4 } else { 7.5 };
        self.submerge_blend = lerp(self.submerge_blend, target_submerge, exp_alpha(sub_rate, dt));

        let target_loading = if matches!(self.state, SharkState::Loading) {
            1.0
        } else {
            0.0
        };
        self.loading_blend = lerp(self.loading_blend, target_loading, exp_alpha(6.0, dt));

        // Movement-triggered boat-wake bow splashes during DorsalCruise:
        // Wake foam plumes spawn ONLY as the cruising dorsal fin slices forward across the water surface!
        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < r.duration);

        if self.submerge_blend > 0.25 {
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
        } else {
            self.last_ripple_xz = None;
        }

        // Normalized swim speed drives S-wave frequency & amplitude
        let raw_speed_norm = if matches!(self.state, SharkState::Loading) {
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

        // Turning roll (banking) & C-curve lateral bend
        let target_turn_bend = (self.yaw_vel * 0.24).clamp(-0.62, 0.62);
        damp_spring(&mut self.turn_bend, &mut self.turn_bend_vel, target_turn_bend, 11.0, dt);

        // Banking into the turn: turning right (+yaw_vel) tilts body smoothly inward
        let target_bank = (self.yaw_vel * 0.16 * (0.35 + self.speed_norm * 0.65))
            .clamp(-0.46, 0.46)
            * (1.0 - self.submerge_blend * 0.75);
        damp_spring(&mut self.bank_roll, &mut self.bank_roll_vel, target_bank, 10.0, dt);

        // Subtle pitch nose-up/down when swimming vertically on screen
        let target_pitch = (-self.vel.y * 0.00055).clamp(-0.22, 0.22) * (1.0 - self.submerge_blend);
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
        let mut roll_twist = 0.0_f32;
        let mut lunge_x = 0.0_f32;
        let mut jump_y = 0.0_f32;
        let mut mouth_open = 0.0_f32;
        let mut bite_style: Option<BiteStyle> = None;
        let mut breach_scale = 1.0_f32;
        let mut blush = 0.0_f32;
        let mut bite_spark_alpha = 0.0_f32;
        let mut fx_roll_splash = 0.0_f32;
        let mut fx_roll_dir = 1.0_f32;
        let mut fx_volume_bubble = None;
        let mut extra_wave_boost = 0.0_f32;
        let mut submerge = submerge;

        let mut eye_mode = if submerge > 0.85 {
            SharkEyeMode::Sleep
        } else if self.blink_timer > self.next_blink {
            SharkEyeMode::Blink
        } else {
            SharkEyeMode::Open
        };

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
                    PawSide::Left => -0.24,
                    PawSide::Right => 0.24,
                    PawSide::Both => -0.16,
                };
                match style {
                    BiteStyle::UpwardLunge => {
                        // Plan A (75%): 3-stage upward-pitched breach lunge seamlessly from current swim pose!
                        // 0.00..0.18 coil dip -> 0.18..0.48 upward breach + wide gaping maw -> 0.48..0.58 CHOMP SNAP -> glide back
                        let windup = if u < 0.18 {
                            smoothstep(0.0, 0.18, u)
                        } else if u < 0.28 {
                            1.0 - smoothstep(0.18, 0.28, u)
                        } else {
                            0.0
                        };
                        let lunge_env = if u < 0.14 {
                            0.0
                        } else if u < 0.48 {
                            smoothstep(0.14, 0.48, u)
                        } else {
                            1.0 - smoothstep(0.48, 0.90, u)
                        };
                        mouth_open = if u < 0.14 {
                            smoothstep(0.0, 0.14, u) * 0.40
                        } else if u < 0.48 {
                            lerp(0.40, 1.0, smoothstep(0.14, 0.36, u))
                        } else if u < 0.57 {
                            lerp(1.0, 0.0, smoothstep(0.48, 0.57, u))
                        } else {
                            0.0
                        };
                        lunge_x = -windup * 3.4 + lunge_env * 6.8;
                        jump_y = -windup * 2.5 + lunge_env * 9.5;
                        breach_scale = 1.0 + lunge_env * 0.16;
                        total_roll += side_tilt * lunge_env;
                        // Pitch sharply UPWARD (~42 deg) so underbelly & gaping arched maw face the cursor!
                        total_pitch += -windup * 0.12 + lunge_env * 0.74;
                        extra_wave_boost = 0.85 * lunge_env + 0.40 * windup;
                        blush = 0.65 * smoothstep(0.48, 0.60, u) * (1.0 - smoothstep(0.86, 1.0, u));
                        if u > 0.47 && u < 0.80 {
                            bite_spark_alpha = ((u - 0.47) / 0.33 * PI).sin();
                        }
                        if u > 0.52 && u < 0.92 {
                            eye_mode = SharkEyeMode::Happy;
                        }
                    }
                    BiteStyle::JawsBreach => {
                        // Plan B (25%): Iconic *Jaws*-poster vertical breach rising from underneath the cursor!
                        // 0.00..0.22 dive under cursor -> 0.22..0.56 vertical upward breach facing camera -> 0.56..0.65 CHOMP SNAP -> splash back
                        let dive = if u < 0.16 {
                            smoothstep(0.0, 0.16, u)
                        } else if u < 0.30 {
                            1.0 - smoothstep(0.16, 0.30, u)
                        } else {
                            0.0
                        };
                        let breach = if u < 0.20 {
                            0.0
                        } else if u < 0.56 {
                            smoothstep(0.20, 0.56, u)
                        } else {
                            1.0 - smoothstep(0.56, 0.94, u)
                        };
                        submerge = submerge.max(dive * 0.92);
                        // Rotate smoothly to face the camera (+PI/2) during the vertical breach!
                        let cam_yaw_diff = wrap_angle(PI * 0.5 - total_yaw);
                        total_yaw = wrap_angle(total_yaw + cam_yaw_diff * breach * 0.88);
                        total_roll += side_tilt * 0.85 * breach;
                        // Steep ~62 deg upward pitch revealing the full *Jaws* gaping maw & double-row teeth!
                        total_pitch += -dive * 0.35 + breach * 1.08;
                        jump_y = -dive * 6.0 + breach * 12.5;
                        breach_scale = 1.0 + breach * 0.30;
                        mouth_open = if u < 0.22 {
                            0.0
                        } else if u < 0.55 {
                            smoothstep(0.22, 0.42, u)
                        } else if u < 0.64 {
                            lerp(1.0, 0.0, smoothstep(0.55, 0.64, u))
                        } else {
                            0.0
                        };
                        extra_wave_boost = 0.95 * breach + 0.50 * dive;
                        fx_roll_splash = (breach * 0.85).clamp(0.0, 0.85);
                        if u > 0.54 && u < 0.86 {
                            bite_spark_alpha = ((u - 0.54) / 0.32 * PI).sin();
                        }
                        if u > 0.60 && u < 0.94 {
                            eye_mode = SharkEyeMode::Happy;
                        }
                    }
                }
            }
            SharkState::BarrelRoll {
                turns,
                target_turns,
                speed,
            } => {
                // Smooth 360° head-first progressive corkscrew barrel roll!
                // Head leads the spin while mid-body & tail follow with smooth organic phase lag!
                total_roll = wrap_angle(turns * TAU);
                let frac = (turns - turns.floor()).abs();
                let roll_env = (frac * PI).sin();
                let rem = (target_turns - turns).abs();
                let twist_fade = smoothstep(0.0, 0.22, rem).min(1.0);
                fx_roll_dir = if speed >= 0.0 || target_turns >= turns {
                    1.0
                } else {
                    -1.0
                };
                // Up to ~68° head-to-tail twist mid-roll, smoothly relaxing to 0° at roll start & completion!
                roll_twist = (0.55 + 0.65 * roll_env) * twist_fade * fx_roll_dir;
                jump_y = roll_env * 5.2 + 2.0;
                extra_wave_boost = 0.45;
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

        // Orbit offset for DorsalCruise and Loading
        let orbit_radius = if self.loading_blend > 0.05 {
            13.5 * self.loading_blend
        } else {
            15.5 * submerge
        };
        let orbit_x = self.cruise_angle.cos() * orbit_radius;
        let orbit_z = self.cruise_angle.sin() * orbit_radius;
        if submerge > 0.05 && !matches!(self.state, SharkState::Bite { .. } | SharkState::BarrelRoll { .. }) {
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
        let base_y = lerp(float_y, 3.8, submerge) + hover_bob + jump_y;
        let water_y = 16.9_f32;

        // S-wave lateral swimming displacement along the 8 spine nodes
        let (spine_x, spine_y, spine_r) = spine_profile(self.variant);
        let wave_amp = (2.4 + (self.speed_norm + extra_wave_boost).min(1.25) * 5.1)
            * (1.0 - submerge * 0.35);
        let mut local_spine = [Vec3::default(); 8];
        let mut spine_wave_z = [0.0_f32; 8];

        for i in 0..8 {
            let frac = i as f32 / 7.0;
            // Traveling sinusoidal wave from snout (i=0) to tail (i=7)
            let phase = self.swim_phase - i as f32 * 0.64;
            // Smooth amplitude envelope: head gently counter-sways, tail whips strongly
            let env = 0.14 + 0.86 * (frac * frac);
            let s_wave = phase.sin() * wave_amp * env;
            // C-curve turn bend bends snout & tail into the turn
            let turn_arc = self.turn_bend * ((frac - 0.35).powi(2) * 14.5 - 1.6);
            let z_lat = s_wave + turn_arc;
            spine_wave_z[i] = z_lat;

            // Gentle length preservation (slight X pull-in when flexing strongly)
            let x_comp = spine_x[i] + lunge_x - z_lat.abs() * 0.08 * frac;
            let y_comp = spine_y[i] + if i == 0 { mouth_open * 1.5 } else { 0.0 };
            local_spine[i] = Vec3::new(x_comp, y_comp, z_lat);
        }

        // Per-node progressive roll (head i=0 leads, tail i=7 lags cleanly during BarrelRoll!)
        let mut spine_rolls = [total_roll; 8];
        for i in 0..8 {
            let frac = i as f32 / 7.0;
            spine_rolls[i] = wrap_angle(total_roll - roll_twist * frac.powf(1.15));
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

        let mut spine = [Vec3::default(); 8];
        for i in 0..8 {
            spine[i] = to_world_roll(local_spine[i], spine_rolls[i]);
        }

        // Subtle head yaw deflection from snout S-wave (compute early so cephalofoil/snout follow head sway)
        let head_wave_yaw = ((local_spine[0].z - local_spine[1].z) / 9.5).atan() * 0.48;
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
                // Bottom-left Great White silhouette anatomy:
                // 1. Taut, gently sloping dorsal brow sweeping cleanly from shoulder to conical snout tip
                let brow_back = to_world_roll(
                    Vec3::new(local_spine[2].x + 0.8, local_spine[2].y + 5.0, local_spine[2].z),
                    spine_rolls[2],
                );
                let brow_tip = to_world(head_offset(-0.4, 0.35, 0.0));
                head_caps.push(SharkCap {
                    a: brow_back,
                    ra: 6.2,
                    b: brow_tip,
                    rb: 1.25,
                });
                // 2. Full rounded lower jaw & throat tucked smoothly behind overhanging snout (tracks S-wave cleanly in 3/4 front!)
                let jaw_back = to_world_roll(
                    Vec3::new(local_spine[2].x + 0.5, local_spine[2].y - 4.6, local_spine[2].z),
                    spine_rolls[2],
                );
                let jaw_front = to_world(Vec3::new(s1.x + 1.4, s1.y - 2.2, lerp(s1.z, s0.z, 0.60)));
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

        // Subtle articulated lower jaw capsule when biting wide open so teeth & pink interior never clip!
        if mouth_open > 0.18 {
            let jaw_ext = (mouth_open - 0.18) / 0.82;
            let jaw_root = to_world(Vec3::new(s1.x + 0.4, s1.y - 3.2, s1.z));
            let jaw_tip_x = match self.variant {
                SharkVariant::WhaleShark => s0.x + 0.2,
                SharkVariant::Hammerhead => s1.x + 5.2,
                _ => s1.x + 5.6,
            };
            let jaw_tip = to_world(Vec3::new(
                jaw_tip_x,
                s1.y - 4.4 - jaw_ext * 2.8,
                lerp(s1.z, s0.z, 0.48),
            ));
            head_caps.push(SharkCap {
                a: jaw_root,
                ra: 5.6,
                b: jaw_tip,
                rb: 3.2 + jaw_ext * 0.5,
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
        let mut dorsal = [Vec3::default(); 5];
        for i in 0..5 {
            dorsal[i] = to_world_roll(dorsal_local[i], spine_rolls[3]);
        }

        // Swept pectoral fins rooted at spine[2], automatically banking when turning
        let s2 = local_spine[2];
        let paddle = (self.swim_phase - 0.8).sin() * (1.2 + self.speed_norm * 1.6);
        let bank_tilt = self.turn_bend * 5.2;

        let (pec_span, pec_radii) = match self.variant {
            SharkVariant::Orca => (21.6_f32, [4.8, 4.5, 3.1, 3.8]), // iconic rounded Orca paddle flippers
            SharkVariant::WhaleShark => (29.2_f32, [5.2, 4.3, 2.4, 4.1]), // wide sweeping Whale Shark wing fins (Image #9!)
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
        let tail_slope_z = (s7.z - s6.z).clamp(-8.0, 8.0);
        let tail_whip = tail_slope_z * 1.45 + (self.swim_phase - 5.1).sin() * (1.8 + self.speed_norm * 2.5);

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
            Vec3::new(s7.x + upper_mid_x, s7.y + upper_mid_y, s7.z + tail_whip * 0.48),
            Vec3::new(s7.x + upper_tip_x, s7.y + upper_tip_y, s7.z + tail_whip * 1.15),
            Vec3::new(s7.x + lower_mid_x, s7.y + lower_mid_y, s7.z + tail_whip * 0.40),
            Vec3::new(s7.x + lower_x, s7.y + lower_y, s7.z + tail_whip * 0.82),
            Vec3::new(s7.x + notch_x, s7.y + 0.6, s7.z + tail_whip * 0.36),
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

        // Bite comic spark world position just ahead of the snapping snout
        let fx_bite_spark = if bite_spark_alpha > 0.04 {
            let spark_local = Vec3::new(
                local_spine[0].x + 11.5,
                local_spine[0].y - 3.6,
                local_spine[0].z,
            );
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
