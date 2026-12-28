use std::f32::consts::{PI, TAU};

use crate::math::{damp_angle, damp_spring, exp_alpha, lerp, smoothstep, wrap_angle, Vec2, Vec3};
use crate::species::{PawSide, SoundCue};

use super::{
    SharkCap, SharkEyeMode, SharkRigPose, SharkRipple, SharkState, SharkVariant,
    SHARK_SCALE_DEFAULT,
};

#[derive(Clone, Copy, Debug)]
struct WaterRipple {
    orbit_xz: Vec2,
    age: f32,
    duration: f32,
}

/// Variant-specific base local spine profile: `(x, y, radius)` from snout (`0`) to caudal base (`7`).
fn spine_profile(variant: SharkVariant) -> ([f32; 8], [f32; 8], [f32; 8]) {
    match variant {
        SharkVariant::Classic => (
            // Sleek, extended, smoothly tapered pointed snout (no blunt forehead bump!)
            [31.0, 18.8, 8.4, -1.2, -10.5, -18.5, -25.2, -31.0],
            [1.6, 0.7, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0],
            [2.35, 8.7, 12.6, 11.9, 9.4, 6.6, 4.3, 2.8],
        ),
        SharkVariant::Hammerhead => (
            // Sleek torpedo body tapering into a crisp neck behind the wide T-shaped cephalofoil
            [25.6, 16.4, 7.8, -1.2, -10.4, -18.4, -25.2, -31.0],
            [0.9, 0.5, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0],
            [4.5, 8.8, 12.2, 11.6, 9.1, 6.4, 4.2, 2.7],
        ),
        SharkVariant::WhaleShark => (
            // Gently flattened, wider cute broad snout with sturdy oceanic torso
            [25.6, 17.6, 8.2, -1.2, -10.5, -18.5, -25.2, -31.0],
            [0.2, 0.2, 0.0, -0.2, -0.4, -0.4, -0.2, 0.0],
            [6.2, 11.2, 13.7, 12.6, 9.8, 6.8, 4.4, 2.9],
        ),
        SharkVariant::Orca => (
            // Sleek pointed dolphin-orca snout with smooth hydrodynamic melon forehead
            [30.6, 18.8, 8.4, -1.2, -10.5, -18.5, -25.2, -31.0],
            [1.1, 0.8, 0.1, -0.2, -0.4, -0.4, -0.2, 0.0],
            [2.7, 9.6, 13.2, 12.4, 9.8, 6.8, 4.4, 2.9],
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

    pub fn on_click(&mut self, side: PawSide) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        if matches!(self.state, SharkState::Bite { .. }) {
            self.pending_bite = Some(side);
            return;
        }
        let duration = match side {
            PawSide::Both => 0.62,
            _ => 0.54,
        };
        self.pending_sound = Some(SoundCue::PawTap);
        self.state = SharkState::Bite {
            timer: 0.0,
            duration,
            side,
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
        match &mut self.state {
            SharkState::Bite {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    if let Some(next_side) = self.pending_bite.take() {
                        let d = if next_side == PawSide::Both { 0.62 } else { 0.54 };
                        self.state = SharkState::Bite {
                            timer: 0.0,
                            duration: d,
                            side: next_side,
                        };
                    } else {
                        self.state = SharkState::Idle;
                    }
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

        // Cursor following & fluid steering
        let reach = 56.0 * self.scale;
        let to_cursor = self.cursor.sub(self.pos);
        let dist_to_cursor = to_cursor.len();
        let can_chase = !matches!(self.state, SharkState::DorsalCruise | SharkState::Loading);

        if can_chase {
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

        // Movement-triggered water ripples during DorsalCruise:
        // Ripples spawn ONLY when the cruising dorsal fin actually moves across the water surface!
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
            let should_spawn = match self.last_ripple_xz {
                None => true,
                Some(prev) => cur_xz.sub(prev).len() >= 8.5,
            };
            if should_spawn {
                if self.ripples.len() >= 10 {
                    self.ripples.remove(0);
                }
                self.ripples.push(WaterRipple {
                    orbit_xz: cur_xz,
                    age: 0.0,
                    duration: 1.35,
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
        let mut lunge_x = 0.0_f32;
        let mut jump_y = 0.0_f32;
        let mut mouth_open = 0.0_f32;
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

        match self.state {
            SharkState::Bite {
                timer,
                duration,
                side,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // 3-beat playful bite: quick windup -> wide-open lunge -> chomp snap -> smooth relax
                let windup = if u < 0.20 {
                    smoothstep(0.0, 0.20, u)
                } else if u < 0.34 {
                    1.0 - smoothstep(0.20, 0.34, u)
                } else {
                    0.0
                };
                let lunge = if u < 0.16 {
                    0.0
                } else if u < 0.42 {
                    smoothstep(0.16, 0.42, u)
                } else {
                    1.0 - smoothstep(0.42, 0.92, u)
                };
                // Open wide during lunge (u = 0.16..0.68), snap cleanly at u = 0.68..0.88
                mouth_open = if u < 0.12 {
                    smoothstep(0.0, 0.12, u) * 0.55
                } else if u < 0.32 {
                    lerp(0.55, 1.0, smoothstep(0.12, 0.32, u))
                } else if u < 0.62 {
                    1.0 - 0.10 * ((u - 0.32) / 0.30 * PI).sin()
                } else {
                    (1.0 - smoothstep(0.62, 0.88, u)).max(0.0)
                };
                lunge_x = -windup * 3.8 + lunge * 10.5;
                jump_y = lunge * 2.8;
                let side_tilt = match side {
                    PawSide::Left => -0.14,
                    PawSide::Right => 0.14,
                    PawSide::Both => 0.0,
                };
                total_roll += side_tilt * lunge;
                total_pitch += windup * 0.12 - lunge * 0.08;
                extra_wave_boost = 0.45 * lunge;
                blush = 0.65 * mouth_open;
                if u > 0.24 && u < 0.78 {
                    bite_spark_alpha = ((u - 0.24) / 0.54 * PI).sin();
                }
                if u > 0.20 && u < 0.72 {
                    eye_mode = SharkEyeMode::Happy;
                }
            }
            SharkState::BarrelRoll {
                turns,
                target_turns,
                speed,
            } => {
                // Smooth 360° longitudinal roll around local X axis
                total_roll = wrap_angle(turns * TAU);
                let frac = (turns - turns.floor()).abs();
                let roll_env = (frac * PI).sin();
                jump_y = roll_env * 5.2 + 2.0;
                extra_wave_boost = 0.45;
                fx_roll_splash = (0.35 + 0.65 * roll_env).min(1.0);
                fx_roll_dir = if speed >= 0.0 || target_turns >= turns {
                    1.0
                } else {
                    -1.0
                };
                blush = 0.55;
                if (target_turns - turns).abs() > 0.12 {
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
        let base_y = lerp(18.2, 3.8, submerge) + hover_bob + jump_y;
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

        // Helper to transform a local shark point into world 3D space
        let to_world = |p: Vec3| -> Vec3 {
            let r = p
                .rotate_x(total_roll)
                .rotate_z(total_pitch)
                .rotate_y(total_yaw);
            Vec3::new(r.x + orbit_x, r.y + base_y, r.z + orbit_z)
        };

        let mut spine = [Vec3::default(); 8];
        for i in 0..8 {
            spine[i] = to_world(local_spine[i]);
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
                // Iconic T-shaped cephalofoil protruding smoothly left & right from the front of the head
                let h_local = [
                    head_offset(-1.4, 0.2, -18.8), // left outer hammer tip (eye perch)
                    head_offset(1.2, 0.3, -9.8),   // left mid bar
                    head_offset(2.2, 0.3, 0.0),    // front scalloped bridge
                    head_offset(1.2, 0.3, 9.8),    // right mid bar
                    head_offset(-1.4, 0.2, 18.8),  // right outer hammer tip (eye perch)
                ];
                let h_radii = [4.75, 4.10, 4.35, 4.10, 4.75];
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
                // Bridge center smoothly back into snout root `spine[0]`
                head_caps.push(SharkCap {
                    a: spine[0],
                    ra: spine_r[0],
                    b: h_world[2],
                    rb: h_radii[2],
                });
                hammer = Some((h_world, h_radii));
            }
            SharkVariant::WhaleShark => {
                // Gently flattened wide rectangular-cute snout corners
                let corner_l = to_world(head_offset(-0.6, -0.3, -6.2));
                let corner_r = to_world(head_offset(-0.6, -0.3, 6.2));
                let cheek_l = to_world(Vec3::new(s1.x + 1.0, s1.y - 0.1, s1.z - 5.2));
                let cheek_r = to_world(Vec3::new(s1.x + 1.0, s1.y - 0.1, s1.z + 5.2));
                head_caps.push(SharkCap {
                    a: corner_l,
                    ra: 4.85,
                    b: corner_r,
                    rb: 4.85,
                });
                head_caps.push(SharkCap {
                    a: corner_l,
                    ra: 4.75,
                    b: cheek_l,
                    rb: 7.4,
                });
                head_caps.push(SharkCap {
                    a: corner_r,
                    ra: 4.75,
                    b: cheek_r,
                    rb: 7.4,
                });
            }
            SharkVariant::Classic | SharkVariant::Orca => {}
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
                // Tall, sleekly swept hammerhead dorsal fin
                [
                    Vec3::new(s3.x + 6.6, s3.y + 9.2, s3.z),
                    Vec3::new(s3.x + 1.2, s3.y + 19.4, s3.z + dorsal_sway * 0.55),
                    Vec3::new(s3.x - 5.6, s3.y + 27.0, s3.z + dorsal_sway),
                    Vec3::new(s3.x - 2.8, s3.y + 16.8, s3.z + dorsal_sway * 0.50),
                    Vec3::new(s3.x - 4.8, s3.y + 9.0, s3.z),
                ],
                [4.6, 3.6, 1.9, 2.7, 4.0],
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
            SharkVariant::Classic => (
                [
                    Vec3::new(s3.x + 6.8, s3.y + 9.4, s3.z),
                    Vec3::new(s3.x + 1.4, s3.y + 18.0, s3.z + dorsal_sway * 0.55),
                    Vec3::new(s3.x - 5.8, s3.y + 24.6, s3.z + dorsal_sway),
                    Vec3::new(s3.x - 3.0, s3.y + 16.0, s3.z + dorsal_sway * 0.50),
                    Vec3::new(s3.x - 5.2, s3.y + 9.2, s3.z),
                ],
                [4.8, 3.8, 2.0, 2.8, 4.2],
            ),
        };
        let mut dorsal = [Vec3::default(); 5];
        for i in 0..5 {
            dorsal[i] = to_world(dorsal_local[i]);
        }

        // Swept pectoral fins rooted at spine[2], automatically banking when turning
        let s2 = local_spine[2];
        let paddle = (self.swim_phase - 0.8).sin() * (1.2 + self.speed_norm * 1.6);
        let bank_tilt = self.turn_bend * 5.2;

        let (pec_span, pec_radii) = match self.variant {
            SharkVariant::Orca => (21.6_f32, [4.8, 4.5, 3.1, 3.8]), // iconic rounded Orca paddle flippers
            SharkVariant::WhaleShark => (24.4_f32, [4.6, 3.8, 2.3, 3.6]),
            _ => (23.6_f32, [4.2, 3.3, 1.85, 3.2]),
        };

        let build_pec = |side: f32| -> [Vec3; 4] {
            let tip_y = -7.8 + side * bank_tilt + paddle * side * 0.7;
            let mid_y = -6.0 + side * bank_tilt * 0.55 + paddle * side * 0.35;
            let sweep_x = -self.speed_norm * 2.2;
            [
                to_world(Vec3::new(s2.x + 2.2, s2.y - 3.8, s2.z + side * 9.0)),
                to_world(Vec3::new(s2.x - 4.4 + sweep_x * 0.5, s2.y + mid_y, s2.z + side * (pec_span * 0.73))),
                to_world(Vec3::new(s2.x - 11.0 + sweep_x, s2.y + tip_y, s2.z + side * pec_span)),
                to_world(Vec3::new(s2.x - 6.2, s2.y - 4.4, s2.z + side * 8.6)),
            ]
        };
        let pec_l = build_pec(-1.0);
        let pec_r = build_pec(1.0);

        // Small cute pelvic fins rooted at spine[5] (Orcas lack pelvic fins, keep minimal ventral taper)
        let s5 = local_spine[5];
        let build_pelvic = |side: f32| -> [Vec3; 2] {
            if self.variant == SharkVariant::Orca {
                [
                    to_world(Vec3::new(s5.x, s5.y - 1.5, s5.z + side * 2.2)),
                    to_world(Vec3::new(s5.x - 1.6, s5.y - 2.0, s5.z + side * 3.2)),
                ]
            } else {
                [
                    to_world(Vec3::new(s5.x + 1.0, s5.y - 3.0, s5.z + side * 4.2)),
                    to_world(Vec3::new(s5.x - 4.8, s5.y - 5.2 + side * bank_tilt * 0.25, s5.z + side * 9.0)),
                ]
            }
        };
        let pelvic_l = build_pelvic(-1.0);
        let pelvic_r = build_pelvic(1.0);
        let pelvic_radii = if self.variant == SharkVariant::Orca {
            [1.6, 1.0]
        } else {
            [2.4, 1.35]
        };

        // Asymmetric lunate crescent caudal fin rooted at spine[7] (upper lobe noticeably longer!)
        let s6 = local_spine[6];
        let s7 = local_spine[7];
        // Tail fin lags slightly behind peduncle lateral slope for authentic fluid hydrofoil whip
        let tail_slope_z = (s7.z - s6.z).clamp(-8.0, 8.0);
        let tail_whip = tail_slope_z * 1.45 + (self.swim_phase - 5.1).sin() * (1.8 + self.speed_norm * 2.5);

        let (lower_x, lower_y) = if self.variant == SharkVariant::Orca {
            (-11.4_f32, -11.8_f32) // fuller graceful orca tail lobe
        } else {
            (-9.0_f32, -9.2_f32)
        };

        let caudal_local = [
            s7,
            Vec3::new(s7.x - 5.4, s7.y + 6.8, s7.z + tail_whip * 0.45),
            Vec3::new(s7.x - 14.2, s7.y + 15.6, s7.z + tail_whip),
            Vec3::new(s7.x - 4.2, s7.y - 4.6, s7.z + tail_whip * 0.40),
            Vec3::new(s7.x + lower_x, s7.y + lower_y, s7.z + tail_whip * 0.82),
            Vec3::new(s7.x - 5.4, s7.y + 0.9, s7.z + tail_whip * 0.36),
        ];
        let mut caudal = [Vec3::default(); 6];
        for i in 0..6 {
            caudal[i] = to_world(caudal_local[i]);
        }
        let caudal_radii = [2.9, 3.2, 1.55, 2.5, 1.45, 2.2];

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
                let fade = (progress / 0.16).min(1.0) * (1.0 - progress).powf(1.25);
                SharkRipple {
                    world_xz: r.orbit_xz,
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
            head_yaw,
            head_pitch: total_pitch,
            eye_mode,
            eye_look,
            mouth_open,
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
