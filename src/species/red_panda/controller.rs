use std::f32::consts::PI;

use crate::math::{damp_angle, damp_spring, exp_alpha, wrap_angle, Vec2};
use crate::species::{PawSide, SoundCue};

use super::gesture::ShakeDetector;
use super::{RedPandaState, SCALE_DEFAULT};

pub struct RedPandaController {
    pub pos: Vec2,
    pub vel: Vec2,
    pub cursor: Vec2,

    pub yaw: f32,
    yaw_vel: f32,
    pub head_yaw_rel: f32,
    head_yaw_vel: f32,
    pub head_pitch: f32,
    pub head_tilt_roll: f32,

    pub state: RedPandaState,
    pub time: f32,
    pub(super) idle_timer: f32,
    pub(super) gait_phase: f32,
    pub(super) blink_timer: f32,
    pub(super) next_blink: f32,

    // Smooth state blends
    pub(super) walk_blend: f32,
    pub(super) trot_blend: f32,
    pub(super) sit_blend: f32,
    pub(super) sleep_blend: f32,
    pub(super) threat_blend: f32,
    pub(super) loading_blend: f32,

    // Tail wave & secondary spring lag
    pub(super) tail_phase: f32,
    pub(super) tail_sway: f32,
    tail_sway_vel: f32,
    pub(super) turn_bend: f32,

    // Input & companion flags
    pub system_loading: bool,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub show_bones: bool,
    pub(super) pending_sound: Option<SoundCue>,

    shake: ShakeDetector,
    wake_accum: f32,
    left_down: bool,
}

impl RedPandaController {
    pub fn new(start_pos: Vec2) -> Self {
        Self {
            pos: start_pos.add(Vec2::new(-64.0, -18.0)),
            vel: Vec2::default(),
            cursor: start_pos,
            yaw: 0.65,
            yaw_vel: 0.0,
            head_yaw_rel: 0.0,
            head_yaw_vel: 0.0,
            head_pitch: 0.0,
            head_tilt_roll: 0.0,
            state: RedPandaState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            gait_phase: 0.0,
            blink_timer: 0.0,
            next_blink: 2.6,
            walk_blend: 0.0,
            trot_blend: 0.0,
            sit_blend: 0.0,
            sleep_blend: 0.0,
            threat_blend: 0.0,
            loading_blend: 0.0,
            tail_phase: 0.0,
            tail_sway: 0.0,
            tail_sway_vel: 0.0,
            turn_bend: 0.0,
            system_loading: false,
            scale: SCALE_DEFAULT,
            paused: false,
            show_dot: true,
            show_bones: false,
            pending_sound: None,
            shake: ShakeDetector::new(),
            wake_accum: 0.0,
            left_down: false,
        }
    }

    #[cfg(test)]
    pub fn reset_stance(&mut self, yaw: f32) {
        self.yaw = yaw;
        self.yaw_vel = 0.0;
        self.head_yaw_rel = 0.0;
        self.head_yaw_vel = 0.0;
        self.vel = Vec2::default();
        self.turn_bend = 0.0;
        self.walk_blend = 0.0;
        self.trot_blend = 0.0;
        self.sit_blend = 0.0;
        self.sleep_blend = 0.0;
        self.threat_blend = 0.0;
        self.state = RedPandaState::Idle;
        self.idle_timer = 0.0;
    }

    pub fn is_sleeping(&self) -> bool {
        matches!(self.state, RedPandaState::Sleep) && self.sleep_blend > 0.72
    }

    pub fn trigger_standing_threat(&mut self, from_shake: bool) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        self.vel = Vec2::default();
        // Face slightly toward viewer/cursor so the standing pose reads clearly
        let to_cursor = self.cursor.sub(self.pos);
        if to_cursor.len() > 8.0 {
            let desired = to_cursor.y.atan2(to_cursor.x);
            self.yaw = wrap_angle(desired);
        }
        self.state = RedPandaState::StandingThreat {
            timer: 0.0,
            duration: 2.35,
            from_shake,
        };
        self.pending_sound = Some(SoundCue::Chirp);
    }

    pub fn on_mouse_move(&mut self, pos: Vec2) {
        let moved = pos.sub(self.cursor).len();
        self.cursor = pos;

        if self.shake.feed(pos, self.time) {
            self.trigger_standing_threat(true);
            return;
        }

        if moved > 0.8 {
            if matches!(self.state, RedPandaState::Sleep) {
                self.wake_accum += moved;
                if self.wake_accum > 14.0 {
                    self.wake_accum = 0.0;
                    self.idle_timer = 0.0;
                    self.state = RedPandaState::Idle;
                }
            } else if !matches!(
                self.state,
                RedPandaState::StandingThreat { .. }
                    | RedPandaState::SpinHop { .. }
                    | RedPandaState::PawSwipe { .. }
            ) {
                self.idle_timer = 0.0;
                if matches!(self.state, RedPandaState::Sit) && pos.sub(self.pos).len() > 68.0 {
                    self.state = RedPandaState::Idle;
                }
            }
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
        match side {
            PawSide::Both => {
                // Middle click -> iconic Standing Threat Pose!
                self.trigger_standing_threat(false);
            }
            PawSide::Left | PawSide::Right => {
                let to_cursor = self.cursor.sub(self.pos);
                if to_cursor.len() > 6.0 {
                    let desired = to_cursor.y.atan2(to_cursor.x);
                    let diff = wrap_angle(desired - self.yaw);
                    self.yaw = wrap_angle(self.yaw + diff * 0.55);
                }
                self.state = RedPandaState::PawSwipe {
                    side,
                    timer: 0.0,
                    duration: 0.54,
                };
                self.pending_sound = Some(SoundCue::PawTap);
            }
        }
    }

    pub fn on_wheel(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        let dir = if delta > 0 { 1.0 } else { -1.0 };
        self.state = RedPandaState::SpinHop {
            timer: 0.0,
            duration: 0.72,
            dir,
            start_yaw: self.yaw,
        };
        self.pending_sound = Some(SoundCue::PawTap);
    }

    pub fn on_volume_key(&mut self, loud: bool) {
        self.idle_timer = 0.0;
        self.wake_accum = 0.0;
        self.state = RedPandaState::Chirp {
            timer: 0.0,
            duration: if loud { 0.95 } else { 0.72 },
            loud,
        };
        if loud {
            self.pending_sound = Some(SoundCue::Chirp);
        }
    }

    pub fn set_system_loading(&mut self, loading: bool) {
        self.system_loading = loading;
        if loading {
            if matches!(
                self.state,
                RedPandaState::Idle | RedPandaState::Sit | RedPandaState::Sleep
            ) {
                self.state = RedPandaState::Loading;
            }
        } else if matches!(self.state, RedPandaState::Loading) {
            self.state = RedPandaState::Idle;
        }
    }

    pub fn update(&mut self, dt_raw: f32) {
        let dt = dt_raw.clamp(0.001, 0.05);
        if self.paused {
            return;
        }

        self.time += dt;

        // Natural blinking cadence
        self.blink_timer += dt;
        if self.blink_timer > self.next_blink + 0.14 {
            self.blink_timer = 0.0;
            let pseudo = ((self.time * 7.31).sin() * 0.5 + 0.5) * 2.4;
            self.next_blink = 2.4 + pseudo;
        }

        // Advance timed action states
        let mut action_done = false;
        match &mut self.state {
            RedPandaState::StandingThreat {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    action_done = true;
                }
            }
            RedPandaState::PawSwipe {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    action_done = true;
                }
            }
            RedPandaState::SpinHop {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    action_done = true;
                }
            }
            RedPandaState::Chirp {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    action_done = true;
                }
            }
            _ => {}
        }
        if action_done {
            self.state = if self.system_loading {
                RedPandaState::Loading
            } else {
                RedPandaState::Idle
            };
            self.idle_timer = 0.0;
        }

        let to_cursor = self.cursor.sub(self.pos);
        let dist = to_cursor.len();
        let stop_radius = 44.0 * self.scale.max(0.8);

        let is_locked_action = matches!(
            self.state,
            RedPandaState::StandingThreat { .. }
                | RedPandaState::PawSwipe { .. }
                | RedPandaState::SpinHop { .. }
                | RedPandaState::Chirp { .. }
                | RedPandaState::Loading
        );

        let mut target_speed = 0.0_f32;
        if !is_locked_action {
            if dist > stop_radius + 14.0 && !matches!(self.state, RedPandaState::Sleep) {
                self.idle_timer = 0.0;
                if dist > stop_radius + 150.0 {
                    self.state = RedPandaState::Trot;
                    target_speed = 235.0;
                } else {
                    self.state = RedPandaState::Walk;
                    target_speed = (dist - stop_radius).clamp(55.0, 165.0);
                }
            } else if matches!(self.state, RedPandaState::Walk | RedPandaState::Trot) {
                if dist < stop_radius + 4.0 {
                    self.state = RedPandaState::Idle;
                    self.idle_timer = 0.0;
                } else {
                    target_speed = (dist - stop_radius).clamp(40.0, 145.0);
                }
            } else {
                self.idle_timer += dt;
                if self.idle_timer > 4.0 {
                    self.state = RedPandaState::Sleep;
                } else if self.idle_timer > 1.25 {
                    self.state = RedPandaState::Sit;
                } else if self.system_loading {
                    self.state = RedPandaState::Loading;
                }
            }
        }

        // Locomotion velocity & facing yaw
        let dir = if dist > 1e-3 {
            to_cursor.scale(1.0 / dist)
        } else {
            Vec2::new(self.yaw.cos(), self.yaw.sin())
        };
        let desired_vel = if target_speed > 0.1 {
            dir.scale(target_speed)
        } else {
            Vec2::default()
        };
        let vel_alpha = exp_alpha(if target_speed > 0.1 { 8.5 } else { 11.0 }, dt);
        self.vel = self.vel.lerp(desired_vel, vel_alpha);
        self.pos = self.pos.add(self.vel.scale(dt));

        let speed = self.vel.len();

        // Yaw & head tracking
        if let RedPandaState::SpinHop {
            timer,
            duration,
            dir: spin_dir,
            start_yaw,
        } = self.state
        {
            let u = (timer / duration).clamp(0.0, 1.0);
            let smooth = u * u * (3.0 - 2.0 * u);
            self.yaw = wrap_angle(start_yaw + spin_dir * smooth * 2.0 * PI);
            self.yaw_vel = 0.0;
            damp_spring(&mut self.head_yaw_rel, &mut self.head_yaw_vel, 0.0, 12.0, dt);
        } else if matches!(self.state, RedPandaState::Sleep) {
            damp_spring(&mut self.head_yaw_rel, &mut self.head_yaw_vel, 0.25, 4.0, dt);
        } else {
            let cursor_yaw = if dist > 6.0 {
                to_cursor.y.atan2(to_cursor.x)
            } else {
                self.yaw
            };
            let rel = wrap_angle(cursor_yaw - self.yaw);
            if speed > 14.0 {
                let move_yaw = self.vel.y.atan2(self.vel.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, move_yaw, 8.2, dt);
                let head_target = wrap_angle(cursor_yaw - self.yaw).clamp(-0.65, 0.65);
                damp_spring(
                    &mut self.head_yaw_rel,
                    &mut self.head_yaw_vel,
                    head_target,
                    11.0,
                    dt,
                );
            } else if matches!(self.state, RedPandaState::StandingThreat { .. }) {
                // During standing threat, gently orient chest toward cursor/front
                damp_angle(&mut self.yaw, &mut self.yaw_vel, cursor_yaw, 5.5, dt);
                let head_target = wrap_angle(cursor_yaw - self.yaw).clamp(-0.45, 0.45);
                damp_spring(
                    &mut self.head_yaw_rel,
                    &mut self.head_yaw_vel,
                    head_target,
                    10.0,
                    dt,
                );
            } else {
                // Gentle ±38° head-only deadzone when idling/sitting
                if rel.abs() > 0.68 {
                    damp_angle(&mut self.yaw, &mut self.yaw_vel, cursor_yaw, 5.8, dt);
                }
                let head_target = wrap_angle(cursor_yaw - self.yaw).clamp(-0.68, 0.68);
                damp_spring(
                    &mut self.head_yaw_rel,
                    &mut self.head_yaw_vel,
                    head_target,
                    10.5,
                    dt,
                );
            }
        }

        // Subtle curious head pitch & tilt
        let pitch_target = if matches!(self.state, RedPandaState::StandingThreat { .. }) {
            0.14
        } else if matches!(self.state, RedPandaState::Sleep) {
            -0.28
        } else if dist < 95.0 {
            -0.12
        } else {
            0.04
        };
        self.head_pitch += (pitch_target - self.head_pitch) * exp_alpha(7.0, dt);

        let tilt_target = if matches!(self.state, RedPandaState::Loading) {
            (self.time * 2.6).sin() * 0.24
        } else if matches!(self.state, RedPandaState::Sit) {
            (self.head_yaw_rel * 0.22).clamp(-0.18, 0.18)
        } else if matches!(self.state, RedPandaState::StandingThreat { .. }) {
            (self.time * 5.2).sin() * 0.08
        } else {
            0.0
        };
        self.head_tilt_roll += (tilt_target - self.head_tilt_roll) * exp_alpha(6.5, dt);

        // Smooth spine turn bend
        let target_bend = (self.yaw_vel * 1.1).clamp(-5.5, 5.5);
        self.turn_bend += (target_bend - self.turn_bend) * exp_alpha(8.0, dt);

        // Gait phase advance (bouncy plush red panda stride)
        let gait_rate = if matches!(self.state, RedPandaState::Trot) {
            2.35
        } else if matches!(self.state, RedPandaState::Walk) {
            1.45 + (speed / 220.0) * 0.65
        } else {
            0.0
        };
        self.gait_phase = (self.gait_phase + gait_rate * dt) % 1.0;

        // Smooth blend envelopes
        let is_walk = matches!(self.state, RedPandaState::Walk) && speed > 10.0;
        let is_trot = matches!(self.state, RedPandaState::Trot) && speed > 10.0;
        let is_sit = matches!(self.state, RedPandaState::Sit);
        let is_sleep = matches!(self.state, RedPandaState::Sleep);
        let is_loading = matches!(self.state, RedPandaState::Loading);

        let threat_target = if let RedPandaState::StandingThreat {
            timer, duration, ..
        } = self.state
        {
            let u = (timer / duration).clamp(0.0, 1.0);
            if u < 0.14 {
                u / 0.14
            } else if u < 0.82 {
                1.0
            } else {
                1.0 - (u - 0.82) / 0.18
            }
        } else {
            0.0
        };

        self.walk_blend += ((if is_walk { 1.0 } else { 0.0 }) - self.walk_blend) * exp_alpha(9.0, dt);
        self.trot_blend += ((if is_trot { 1.0 } else { 0.0 }) - self.trot_blend) * exp_alpha(9.0, dt);
        self.sit_blend += ((if is_sit { 1.0 } else { 0.0 }) - self.sit_blend) * exp_alpha(5.0, dt);
        self.sleep_blend +=
            ((if is_sleep { 1.0 } else { 0.0 }) - self.sleep_blend) * exp_alpha(3.2, dt);
        self.threat_blend += (threat_target - self.threat_blend) * exp_alpha(16.0, dt);
        self.loading_blend +=
            ((if is_loading { 1.0 } else { 0.0 }) - self.loading_blend) * exp_alpha(6.0, dt);

        // Fluffy tail wave phase & secondary sway spring
        let tail_freq = if is_sleep {
            0.0
        } else if threat_target > 0.2 {
            1.6
        } else if is_trot {
            3.4
        } else {
            1.75
        };
        self.tail_phase += tail_freq * dt;
        let sway_target = (self.tail_phase * 2.0).sin() * (1.0 - self.sleep_blend)
            - (self.yaw_vel * 0.22).clamp(-0.8, 0.8);
        damp_spring(&mut self.tail_sway, &mut self.tail_sway_vel, sway_target, 6.5, dt);
    }
}
