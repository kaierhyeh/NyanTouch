use std::collections::VecDeque;
use std::f32::consts::PI;

use crate::math::{damp_angle, damp_spring, exp_alpha, lerp, smoothstep, wrap_angle, Vec2};
use crate::species::{PawSide, SoundCue};

use super::{SparrowState, SparrowVariant, SCALE_DEFAULT};

struct CursorSample {
    pos: Vec2,
    time: f32,
}

/// Interactive behavioral controller for the Round Sparrow (肥球雀 / 麻糬雀).
pub struct SparrowController {
    pub pos: Vec2,
    pub vel: Vec2,
    pub cursor: Vec2,
    pub cursor_vel: Vec2,
    cursor_hist: VecDeque<CursorSample>,

    pub yaw: f32,
    yaw_vel: f32,
    pub head_yaw_rel: f32,
    head_yaw_vel: f32,
    pub head_pitch_rel: f32,
    pub head_roll_rel: f32,
    head_roll_vel: f32,

    pub state: SparrowState,
    pub time: f32,
    pub(super) idle_timer: f32,
    wake_accum: f32,

    // Hopping & flapping locomotion phases
    pub(super) hop_phase: f32,
    pub(super) hop_blend: f32,
    pub(super) flap_phase: f32,
    pub(super) flap_blend: f32,
    pub(super) hover_height: f32,

    // Mochi puff-ball sleep & loading blends
    pub(super) puff_blend: f32,
    pub(super) loading_blend: f32,

    // Blink & idle curiosity
    pub(super) blink_timer: f32,
    next_blink: f32,
    curiosity_tilt: f32,
    next_curiosity: f32,

    // Rapid chained click pecking
    pending_pecks: u32,
    last_peck_tilt: f32,
    pub(super) peck_spark_timer: f32,
    pub(super) peck_spark_seed: f32,

    // Common companion settings
    pub variant: SparrowVariant,
    pub system_loading: bool,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub show_bones: bool,
    pub(super) pending_sound: Option<SoundCue>,
}

impl SparrowController {
    pub fn new(start_pos: Vec2) -> Self {
        Self {
            pos: start_pos.add(Vec2::new(-56.0, -18.0)),
            vel: Vec2::default(),
            cursor: start_pos,
            cursor_vel: Vec2::default(),
            cursor_hist: VecDeque::with_capacity(32),
            yaw: 0.58,
            yaw_vel: 0.0,
            head_yaw_rel: 0.0,
            head_yaw_vel: 0.0,
            head_pitch_rel: 0.0,
            head_roll_rel: 0.0,
            head_roll_vel: 0.0,
            state: SparrowState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            wake_accum: 0.0,
            hop_phase: 0.0,
            hop_blend: 0.0,
            flap_phase: 0.0,
            flap_blend: 0.0,
            hover_height: 0.0,
            puff_blend: 0.0,
            loading_blend: 0.0,
            blink_timer: 0.0,
            next_blink: 2.6,
            curiosity_tilt: 0.0,
            next_curiosity: 1.9,
            pending_pecks: 0,
            last_peck_tilt: 1.0,
            peck_spark_timer: 0.0,
            peck_spark_seed: 0.0,
            variant: SparrowVariant::default(),
            system_loading: false,
            scale: SCALE_DEFAULT,
            paused: false,
            show_dot: true,
            show_bones: false,
            pending_sound: None,
        }
    }

    pub fn set_variant(&mut self, variant: SparrowVariant) {
        self.variant = variant;
    }

    pub fn is_sleeping(&self) -> bool {
        matches!(self.state, SparrowState::Sleep) && self.puff_blend > 0.90
    }

    pub fn on_mouse_move(&mut self, pos: Vec2) {
        let moved = pos.sub(self.cursor).len();
        self.cursor = pos;
        self.cursor_hist.push_back(CursorSample {
            pos,
            time: self.time,
        });
        while self.cursor_hist.len() > 32 {
            self.cursor_hist.pop_front();
        }

        let target_t = self.time - 0.05;
        let mut ref_sample = self.cursor_hist.front();
        for s in &self.cursor_hist {
            if s.time <= target_t {
                ref_sample = Some(s);
            } else {
                break;
            }
        }
        if let Some(s) = ref_sample {
            let dt = (self.time - s.time).max(0.016);
            self.cursor_vel = pos.sub(s.pos).scale(1.0 / dt);
        }

        if moved > 0.5 && matches!(self.state, SparrowState::Sleep) {
            self.wake_accum += moved;
            if self.wake_accum >= 8.0 {
                self.idle_timer = 0.0;
                self.wake_accum = 0.0;
                self.state = SparrowState::Idle;
            }
        }
    }

    pub fn on_left_down(&mut self) {
        self.on_click(PawSide::Left);
    }

    pub fn on_left_up(&mut self) {
        // Sparrow pecks on click/down; release is a clean no-op.
    }

    pub fn on_click(&mut self, side: PawSide) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;

        let next_tilt = match side {
            PawSide::Left => -1.0,
            PawSide::Right => 1.0,
            PawSide::Both => -self.last_peck_tilt,
        };

        match &mut self.state {
            SparrowState::Peck {
                timer,
                duration,
                combo,
                tilt_sign,
            } => {
                // Rapid click chaining: if we're past the first strike, immediately chain another
                // faster enthusiastic peck; otherwise queue up to 4 rapid chained pecks!
                if *timer >= *duration * 0.42 {
                    *combo = (*combo + 1).min(12);
                    *tilt_sign = if side == PawSide::Both {
                        -*tilt_sign
                    } else {
                        -self.last_peck_tilt
                    };
                    self.last_peck_tilt = *tilt_sign;
                    *timer = 0.04;
                    *duration = 0.24;
                    self.peck_spark_timer = 0.24;
                    self.peck_spark_seed += 1.37;
                    self.pending_sound = Some(SoundCue::PawTap);
                } else {
                    self.pending_pecks = (self.pending_pecks + 1).min(4);
                }
            }
            _ => {
                self.last_peck_tilt = next_tilt;
                self.pending_pecks = 0;
                self.peck_spark_timer = 0.26;
                self.peck_spark_seed += 1.13;
                self.pending_sound = Some(SoundCue::PawTap);
                self.state = SparrowState::Peck {
                    timer: 0.0,
                    duration: 0.34,
                    tilt_sign: next_tilt,
                    combo: 1,
                };
            }
        }
    }

    pub fn on_wheel(&mut self, delta: i32) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        self.pending_pecks = 0;

        let dir = if delta <= 0 { 1.0 } else { -1.0 };
        let boost = (delta.abs() as f32 / 120.0).clamp(0.6, 2.5);

        match &mut self.state {
            SparrowState::Roll {
                turns,
                target_turns,
                speed,
                finishing,
                ..
            } => {
                *finishing = false;
                *speed = (*speed + dir * 0.95 * boost).clamp(-3.2, 3.2);
                if speed.abs() < 1.5 {
                    *speed = dir * 1.5;
                }
                let next_goal = if dir > 0.0 {
                    (*turns + 0.9).ceil().max(*target_turns)
                } else {
                    (*turns - 0.9).floor().min(*target_turns)
                };
                *target_turns = next_goal;
            }
            _ => {
                self.state = SparrowState::Roll {
                    turns: 0.0,
                    target_turns: dir,
                    speed: dir * (1.75 * boost).clamp(1.55, 2.6),
                    tuck: 0.0,
                    finishing: false,
                };
            }
        }
    }

    pub fn on_volume_key(&mut self, loud: bool) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        self.pending_pecks = 0;
        if loud {
            self.pending_sound = Some(SoundCue::BirdChirp(self.variant));
        }
        self.state = SparrowState::Chirp {
            timer: 0.0,
            duration: if loud { 1.05 } else { 0.85 },
            loud,
        };
    }

    pub fn set_system_loading(&mut self, loading: bool) {
        self.system_loading = loading;
        if loading {
            if matches!(self.state, SparrowState::Idle | SparrowState::Sleep) {
                self.state = SparrowState::Loading;
            }
        } else if matches!(self.state, SparrowState::Loading) {
            self.state = SparrowState::Idle;
            self.idle_timer = 0.0;
        }
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        self.time += dt;

        // Decay cursor velocity when mouse stops moving
        if let Some(last) = self.cursor_hist.back() {
            if self.time - last.time > 0.06 {
                self.cursor_vel = self.cursor_vel.scale(0.80);
            }
        }

        if self.peck_spark_timer > 0.0 {
            self.peck_spark_timer = (self.peck_spark_timer - dt).max(0.0);
        }

        // Advance active action states
        match &mut self.state {
            SparrowState::Peck {
                timer,
                duration,
                tilt_sign,
                combo,
            } => {
                let prev_t = *timer;
                *timer += dt;
                // Trigger spark right at beak-ground contact apex (~42% of peck cycle)
                let impact_t = *duration * 0.42;
                if prev_t < impact_t && *timer >= impact_t {
                    self.peck_spark_timer = 0.24;
                    self.peck_spark_seed += 1.71;
                }
                if *timer >= *duration {
                    if self.pending_pecks > 0 {
                        self.pending_pecks -= 1;
                        *combo = (*combo + 1).min(12);
                        *tilt_sign = -*tilt_sign;
                        self.last_peck_tilt = *tilt_sign;
                        *timer = 0.0;
                        *duration = 0.24;
                        self.pending_sound = Some(SoundCue::PawTap);
                    } else {
                        self.state = SparrowState::Idle;
                    }
                }
            }
            SparrowState::Roll {
                turns,
                target_turns,
                speed,
                tuck,
                finishing,
            } => {
                if !*finishing {
                    let remaining = *target_turns - *turns;
                    let dir = if remaining >= 0.0 { 1.0 } else { -1.0 };
                    let desired_speed = if remaining.abs() < 0.45 {
                        dir * (0.65 + remaining.abs() * 2.1)
                    } else {
                        dir * speed.abs().clamp(1.55, 3.0)
                    };
                    *speed = lerp(*speed, desired_speed, exp_alpha(9.0, dt));

                    let near_end = remaining.abs() < 0.30;
                    let target_tuck = if near_end {
                        smoothstep(0.0, 0.30, remaining.abs()) * 0.78 + 0.22
                    } else {
                        1.0
                    };
                    *tuck = lerp(*tuck, target_tuck, exp_alpha(13.0, dt));

                    let spin_ramp = 0.32 + 0.68 * smoothstep(0.0, 0.72, *tuck);
                    let step = *speed * spin_ramp * dt;
                    if (remaining > 0.0 && step >= remaining)
                        || (remaining < 0.0 && step <= remaining)
                    {
                        *turns = *target_turns;
                        *speed = 0.0;
                        *finishing = true;
                    } else {
                        *turns += step;
                    }
                } else {
                    *tuck = lerp(*tuck, 0.0, exp_alpha(9.5, dt));
                    if *tuck < 0.025 {
                        self.state = SparrowState::Idle;
                    }
                }
            }
            SparrowState::Chirp {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = SparrowState::Idle;
                }
            }
            _ => {}
        }

        // Cursor chasing & orientation
        let reach = 48.0 * self.scale;
        let to_cursor = self.cursor.sub(self.pos);
        let dist_to_cursor = to_cursor.len();
        let can_move = !matches!(self.state, SparrowState::Roll { .. })
            && !(matches!(self.state, SparrowState::Sleep) && self.puff_blend > 0.55);

        let mut turned_yaw = false;
        if can_move {
            let lead_pos = self.cursor.add(self.cursor_vel.scale(0.06));
            let to_lead = lead_pos.sub(self.pos);
            let dist = to_lead.len();

            if dist > reach * 0.94 && !matches!(self.state, SparrowState::Peck { .. }) {
                let dir = to_lead.normalized();
                let target_pos = lead_pos.sub(dir.scale(reach));
                let follow_rate = if dist > 180.0 || self.cursor_vel.len() > 360.0 {
                    15.5
                } else {
                    10.5
                };
                let desired_vel = target_pos.sub(self.pos).scale(follow_rate);
                self.vel = self.vel.lerp(desired_vel, exp_alpha(16.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                let desired_yaw = to_lead.y.atan2(to_lead.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 16.0, dt);
                turned_yaw = true;
            } else {
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(14.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                if dist_to_cursor > 8.0 {
                    let desired_yaw = to_cursor.y.atan2(to_cursor.x);
                    let err = wrap_angle(desired_yaw - self.yaw).abs();
                    if matches!(self.state, SparrowState::Peck { .. } | SparrowState::Chirp { .. })
                        || err > 0.65
                    {
                        damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 9.5, dt);
                        turned_yaw = true;
                    }
                }
            }
        } else {
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(11.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
        }

        if !turned_yaw {
            self.yaw_vel *= (-14.0 * dt).exp();
            if self.yaw_vel.abs() < 0.02 {
                self.yaw_vel = 0.0;
            }
        }

        let speed = self.vel.len();
        let cursor_speed = self.cursor_vel.len();

        // Locomotion & idle/sleep state transitions
        if matches!(
            self.state,
            SparrowState::Idle
                | SparrowState::Hop
                | SparrowState::FlapGlide
                | SparrowState::Sleep
                | SparrowState::Loading
        ) {
            let moving = match self.state {
                SparrowState::Hop | SparrowState::FlapGlide => speed > 18.0,
                _ => speed > 32.0,
            };

            if moving {
                self.idle_timer = 0.0;
                // Hysteresis between slow/moderate Both-Feet Hopping and high-speed Rapid Wing-Flap Low Glide
                let enter_flap = speed > 310.0 || (speed > 175.0 && cursor_speed > 420.0);
                let stay_flap = speed > 210.0 || cursor_speed > 300.0;
                self.state = match self.state {
                    SparrowState::FlapGlide if stay_flap => SparrowState::FlapGlide,
                    _ if enter_flap => SparrowState::FlapGlide,
                    _ => SparrowState::Hop,
                };
            } else if self.system_loading {
                self.state = SparrowState::Loading;
            } else {
                self.idle_timer += dt;
                if matches!(
                    self.state,
                    SparrowState::Hop | SparrowState::FlapGlide | SparrowState::Loading
                ) {
                    self.state = SparrowState::Idle;
                }
                if self.idle_timer >= 3.6 {
                    if !matches!(self.state, SparrowState::Sleep) {
                        self.wake_accum = 0.0;
                    }
                    self.state = SparrowState::Sleep;
                }
            }
        }

        // Advance locomotion phases & smooth blends
        let is_hopping = matches!(self.state, SparrowState::Hop);
        let is_flapping = matches!(self.state, SparrowState::FlapGlide);
        let is_sleeping = matches!(self.state, SparrowState::Sleep);
        let is_loading = matches!(self.state, SparrowState::Loading);

        if is_hopping {
            // Rhythmic "蹦、蹦、蹦" both-feet hop cycle (~3.0 to 4.2 hops/sec)
            let hop_freq = (2.7 + speed / 145.0).clamp(2.7, 4.3);
            self.hop_phase = (self.hop_phase + dt * hop_freq) % 1.0;
        } else if self.hop_blend > 0.02 {
            // Finish landing gracefully so feet don't freeze mid-air
            if self.hop_phase > 0.14 && self.hop_phase < 0.84 {
                self.hop_phase = (self.hop_phase + dt * 3.8).min(0.86);
            } else {
                self.hop_phase = 0.0;
            }
        } else {
            self.hop_phase = 0.0;
        }

        if is_flapping {
            // Smooth 8.5-10.5 Hz avian wingbeat (6-7 frames/cycle at 60 FPS -> zero strobe/wagon-wheel lag!)
            let flap_hz = (8.5 + (speed / 360.0).clamp(0.0, 2.0)).clamp(8.5, 10.5);
            self.flap_phase = (self.flap_phase + dt * flap_hz) % 1.0;
        } else if self.flap_blend > 0.05 {
            self.flap_phase = (self.flap_phase + dt * 7.5) % 1.0;
        }

        self.hop_blend = lerp(
            self.hop_blend,
            if is_hopping { 1.0 } else { 0.0 },
            exp_alpha(if is_hopping { 14.0 } else { 10.0 }, dt),
        );
        self.flap_blend = lerp(
            self.flap_blend,
            if is_flapping { 1.0 } else { 0.0 },
            exp_alpha(if is_flapping { 11.0 } else { 8.0 }, dt),
        );
        self.hover_height = lerp(
            self.hover_height,
            if is_flapping { 16.5 } else { 0.0 },
            exp_alpha(10.0, dt),
        );
        self.puff_blend = lerp(
            self.puff_blend,
            if is_sleeping { 1.0 } else { 0.0 },
            exp_alpha(if is_sleeping { 4.2 } else { 12.0 }, dt),
        );
        self.loading_blend = lerp(
            self.loading_blend,
            if is_loading { 1.0 } else { 0.0 },
            exp_alpha(8.0, dt),
        );

        // Head gaze tracking & cute sparrow head-tilts
        let desired_head_yaw = if matches!(self.state, SparrowState::Sleep | SparrowState::Roll { .. })
        {
            0.0
        } else if dist_to_cursor > 6.0 {
            let aim = to_cursor.y.atan2(to_cursor.x);
            wrap_angle(aim - self.yaw).clamp(-0.62, 0.62)
        } else {
            0.0
        };
        damp_spring(
            &mut self.head_yaw_rel,
            &mut self.head_yaw_vel,
            desired_head_yaw,
            18.0,
            dt,
        );

        // Occasional cute bird head-tilt when perched idle
        self.next_curiosity -= dt;
        if self.next_curiosity <= 0.0 {
            self.next_curiosity = 2.4 + ((self.time * 1.9).sin().abs()) * 2.2;
            self.curiosity_tilt = if self.curiosity_tilt.abs() < 0.05 {
                if (self.time * 3.1).sin() >= 0.0 {
                    0.18
                } else {
                    -0.18
                }
            } else {
                0.0
            };
        }

        let target_head_roll = match self.state {
            SparrowState::Peck {
                timer,
                duration,
                tilt_sign,
                ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.18, u) * (1.0 - smoothstep(0.76, 1.0, u));
                tilt_sign * 0.36 * env
            }
            SparrowState::Loading => (self.time * 4.4).sin() * 0.30,
            SparrowState::Idle => self.curiosity_tilt,
            SparrowState::Chirp { .. } => (self.time * 11.0).sin() * 0.14,
            _ => 0.0,
        };
        damp_spring(
            &mut self.head_roll_rel,
            &mut self.head_roll_vel,
            target_head_roll,
            19.0,
            dt,
        );

        let target_head_pitch = match self.state {
            SparrowState::Peck {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // Crisp fast downward peck strike peaking at u ≈ 0.42
                let strike = if u < 0.42 {
                    smoothstep(0.0, 0.42, u)
                } else {
                    1.0 - smoothstep(0.42, 0.96, u)
                };
                -0.68 * strike
            }
            SparrowState::Chirp {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.15, u) * (1.0 - smoothstep(0.80, 1.0, u));
                0.24 * env
            }
            SparrowState::FlapGlide => -0.10,
            SparrowState::Idle => {
                if dist_to_cursor < 120.0 {
                    -0.08
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        self.head_pitch_rel = lerp(self.head_pitch_rel, target_head_pitch, exp_alpha(22.0, dt));

        // Natural blinking timer
        if self.blink_timer > 0.0 {
            self.blink_timer = (self.blink_timer - dt).max(0.0);
        } else {
            self.next_blink -= dt;
            if self.next_blink <= 0.0 {
                self.blink_timer = 0.13;
                self.next_blink = 2.4 + ((self.time * 2.3).sin().abs()) * 2.8;
            }
        }
    }

    /// Helper used by tests and snapshots to cleanly snap orientation & settle idle pose.
    #[cfg(test)]
    pub fn set_facing(&mut self, yaw: f32) {
        self.yaw = wrap_angle(yaw);
        self.yaw_vel = 0.0;
        self.head_yaw_rel = 0.0;
        self.head_yaw_vel = 0.0;
        self.curiosity_tilt = 0.0;
        self.head_roll_rel = 0.0;
        self.head_roll_vel = 0.0;
        self.cursor = self.pos.add(Vec2::new(yaw.cos() * 48.0, yaw.sin() * 48.0));
    }

    #[allow(dead_code)]
    pub(super) fn hop_arc_metrics(&self) -> (f32, f32, f32) {
        // Returns (airborne_y, squash_y, leg_tuck) for the current hop_phase in 0..1.
        let p = self.hop_phase;
        if p < 0.14 {
            // Anticipation crouch squash
            let u = smoothstep(0.0, 0.14, p);
            (0.0, lerp(1.0, 0.86, u), 0.0)
        } else if p < 0.78 {
            // Parabolic airborne arc
            let u = (p - 0.14) / 0.64;
            let arc = (u * PI).sin();
            let height = arc * 25.0;
            let stretch = 1.0 + (1.0 - (u * 2.0 - 1.0).abs()) * 0.11;
            let tuck = smoothstep(0.0, 0.22, u) * (1.0 - smoothstep(0.76, 1.0, u));
            (height, stretch, tuck)
        } else {
            // Landing cushion squash & rebound
            let u = (p - 0.78) / 0.22;
            let sq = 1.0 - (u * PI).sin() * 0.15;
            (0.0, sq, 0.0)
        }
    }
}
