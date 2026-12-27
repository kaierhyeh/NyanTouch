use std::collections::VecDeque;
use std::f32::consts::PI;

use crate::math::{
    damp_angle, damp_spring, exp_alpha, lerp, smoothstep, solve_two_bone_ik, wrap_angle, Vec2, Vec3,
};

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
    pub fx_yarn: Option<(Vec2, f32, f32)>,
    pub shadow_scale: f32,
    pub body_stretch: f32,
    pub roll_blend: f32,
    pub sleep_blend: f32,
}

struct CursorSample {
    pos: Vec2,
    time: f32,
}

/// Detects deliberate gentle back-and-forth petting (`Purr`) vs. vigorous hard shaking (`Dizzy`).
struct GestureDetector {
    last_pos: Vec2,
    stroke_start: Vec2,
    stroke_len: f32,
    stroke_dir: Vec2,
    reversals: VecDeque<(f32, f32, f32)>, // (timestamp, length, speed)
    cooldown_until: f32,
    initialized: bool,
}

impl GestureDetector {
    fn new() -> Self {
        Self {
            last_pos: Vec2::default(),
            stroke_start: Vec2::default(),
            stroke_len: 0.0,
            stroke_dir: Vec2::new(1.0, 0.0),
            reversals: VecDeque::with_capacity(28),
            cooldown_until: 0.0,
            initialized: false,
        }
    }

    /// Returns `Some(true)` for hard shake (`Dizzy`), `Some(false)` for deliberate gentle shake (`Purr`).
    fn feed(&mut self, pos: Vec2, now: f32, cat_pos: Vec2) -> Option<bool> {
        if !self.initialized {
            self.last_pos = pos;
            self.stroke_start = pos;
            self.initialized = true;
            return None;
        }

        let delta = pos.sub(self.last_pos);
        let step = delta.len();
        self.last_pos = pos;
        if step < 2.0 {
            return None;
        }

        let dir = delta.scale(1.0 / step);
        self.stroke_len += step;

        let dot = dir.x * self.stroke_dir.x + dir.y * self.stroke_dir.y;
        if dot < -0.40 && self.stroke_len > 15.0 {
            let dt = self
                .reversals
                .back()
                .map(|(t, _, _)| (now - *t).max(0.018))
                .unwrap_or(0.14);
            let seg_len = pos.sub(self.stroke_start).len();
            let speed = seg_len / dt;

            self.reversals.push_back((now, seg_len, speed));
            while self.reversals.len() > 24 {
                self.reversals.pop_front();
            }

            self.stroke_start = pos;
            self.stroke_len = 0.0;
            self.stroke_dir = dir;
        } else if self.stroke_len <= 15.0 {
            self.stroke_dir = dir;
        }

        while let Some(&(t, _, _)) = self.reversals.front() {
            if now - t > 2.4 {
                self.reversals.pop_front();
            } else {
                break;
            }
        }

        if now < self.cooldown_until {
            return None;
        }

        // Hard shake -> Dizzy: >= 5 rapid vigorous reversals within 0.95s
        let hard_strokes: Vec<&(f32, f32, f32)> = self
            .reversals
            .iter()
            .filter(|&&(t, len, spd)| now - t <= 0.95 && len >= 55.0 && spd >= 1050.0)
            .collect();
        if hard_strokes.len() >= 5 {
            let avg_spd = hard_strokes.iter().map(|s| s.2).sum::<f32>() / hard_strokes.len() as f32;
            if avg_spd >= 1200.0 {
                self.reversals.clear();
                self.cooldown_until = now + 4.2;
                return Some(true);
            }
        }

        // Gentle shake / petting -> Purr (higher criteria to avoid accidental triggers):
        // >= 5 deliberate back-and-forth strokes within 2.2s, held >= 0.55s, close to the cat
        let dist_to_cat = pos.sub(cat_pos).len();
        let gentle_strokes: Vec<&(f32, f32, f32)> = self
            .reversals
            .iter()
            .filter(|&&(t, len, spd)| {
                now - t <= 2.2 && (18.0..=170.0).contains(&len) && (75.0..=720.0).contains(&spd)
            })
            .collect();
        if gentle_strokes.len() >= 5 && dist_to_cat < 185.0 {
            let span = gentle_strokes.last().unwrap().0 - gentle_strokes.first().unwrap().0;
            if span >= 0.55 {
                self.reversals.clear();
                self.cooldown_until = now + 4.0;
                return Some(false);
            }
        }

        None
    }
}

pub struct CatController {
    pub pos: Vec2,
    pub vel: Vec2,
    pub cursor: Vec2,
    pub cursor_vel: Vec2,
    cursor_hist: VecDeque<CursorSample>,

    pub yaw: f32,
    yaw_vel: f32,
    pub head_yaw_rel: f32,
    head_yaw_vel: f32,
    pub head_pitch: f32,
    pub head_tilt_roll: f32,

    pub state: CatState,
    pub time: f32,
    idle_timer: f32,
    gait_phase: f32,
    blink_timer: f32,
    next_blink: f32,

    sit_blend: f32,
    lie_blend: f32,
    sleep_blend: f32,
    drowsy_blend: f32,
    trot_blend: f32,
    run_blend: f32,
    walk_blend: f32,
    loading_blend: f32,

    // Smooth integrated tail wave phase + 3-stage cascaded soft ribbon springs
    tail_phase: f32,
    tail_tip_phase: f32,
    tail_sway: f32,
    tail_sway_vel: f32,
    tail_mid_lag: f32,
    tail_mid_lag_vel: f32,
    tail_tip_lag: f32,
    tail_tip_lag_vel: f32,
    tail_lift: f32,
    tail_lift_vel: f32,

    body_lean: f32,
    body_lean_vel: f32,
    turn_bend: f32,
    pivot_blend: f32,
    pivot_hold: f32,
    wake_accum: f32,

    // Drag-yarn interactive state
    left_down: bool,
    drag_start: Vec2,
    dragging_yarn: bool,
    yarn_alpha: f32,
    yarn_angle: f32,
    yarn_offset: Vec2,

    pub system_loading: bool,

    pub coat: Coat,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub show_bones: bool,

    gesture: GestureDetector,
    pending_swat: Option<PawSide>,
}

impl CatController {
    pub fn new(start_pos: Vec2) -> Self {
        Self {
            pos: start_pos.add(Vec2::new(-64.0, -20.0)),
            vel: Vec2::default(),
            cursor: start_pos,
            cursor_vel: Vec2::default(),
            cursor_hist: VecDeque::with_capacity(32),
            yaw: 0.55,
            yaw_vel: 0.0,
            head_yaw_rel: 0.0,
            head_yaw_vel: 0.0,
            head_pitch: 0.0,
            head_tilt_roll: 0.0,
            state: CatState::Idle,
            time: 0.0,
            idle_timer: 0.0,
            gait_phase: 0.0,
            blink_timer: 0.0,
            next_blink: 2.8,
            sit_blend: 0.0,
            lie_blend: 0.0,
            sleep_blend: 0.0,
            drowsy_blend: 0.0,
            trot_blend: 0.0,
            run_blend: 0.0,
            walk_blend: 0.0,
            loading_blend: 0.0,
            tail_phase: 0.0,
            tail_tip_phase: 0.0,
            tail_sway: 0.0,
            tail_sway_vel: 0.0,
            tail_mid_lag: 0.0,
            tail_mid_lag_vel: 0.0,
            tail_tip_lag: 0.0,
            tail_tip_lag_vel: 0.0,
            tail_lift: 0.80,
            tail_lift_vel: 0.0,
            body_lean: 0.0,
            body_lean_vel: 0.0,
            turn_bend: 0.0,
            pivot_blend: 0.0,
            pivot_hold: 0.0,
            wake_accum: 0.0,
            left_down: false,
            drag_start: start_pos,
            dragging_yarn: false,
            yarn_alpha: 0.0,
            yarn_angle: 0.0,
            yarn_offset: Vec2::new(36.0, 4.0),
            system_loading: false,
            coat: Coat::Black,
            scale: SCALE_LARGE,
            paused: false,
            show_dot: true,
            show_bones: false,
            gesture: GestureDetector::new(),
            pending_swat: None,
        }
    }

    pub fn on_mouse_move(&mut self, pos: Vec2) {
        let prev_cursor = self.cursor;
        let moved = pos.sub(prev_cursor).len();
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

        if self.left_down {
            if !self.dragging_yarn && pos.sub(self.drag_start).len() > 18.0 {
                self.dragging_yarn = true;
                self.idle_timer = 0.0;
                if matches!(
                    self.state,
                    CatState::Sleep
                        | CatState::WakeStretch { .. }
                        | CatState::LieDown
                        | CatState::Sit
                        | CatState::Loading
                ) {
                    self.state = CatState::Idle;
                }
            }
            if self.dragging_yarn {
                let delta = pos.sub(prev_cursor);
                let dir_sign = if delta.x.abs() >= delta.y.abs() {
                    delta.x.signum()
                } else {
                    delta.y.signum()
                };
                self.yarn_angle += delta.len() * 0.055 * if dir_sign == 0.0 { 1.0 } else { dir_sign };
            }
        }

        if moved > 0.5
            && matches!(
                self.state,
                CatState::Sleep | CatState::LieDown | CatState::Sit
            )
        {
            self.wake_accum += moved;
            if matches!(self.state, CatState::Sleep) && self.sleep_blend > 0.60 {
                // Accumulate across high-Hz 1-2px Windows mouse events so waking from deep sleep
                // ALWAYS reliably triggers the adorable WakeUp + Stretch!
                if self.wake_accum >= 10.0 {
                    self.idle_timer = 0.0;
                    self.wake_accum = 0.0;
                    if pos.sub(self.pos).len() < 340.0 {
                        self.state = CatState::WakeStretch {
                            timer: 0.0,
                            duration: 1.75,
                        };
                    } else {
                        self.state = CatState::Idle;
                    }
                }
            } else if self.wake_accum >= 8.0 {
                self.idle_timer = 0.0;
                self.wake_accum = 0.0;
                self.state = CatState::Idle;
            }
        }
        if matches!(self.state, CatState::WakeStretch { .. }) && pos.sub(self.pos).len() > 350.0 {
            self.state = CatState::Idle;
        }

        if !self.dragging_yarn
            && !matches!(
                self.state,
                CatState::Dizzy { .. }
                    | CatState::Purr { .. }
                    | CatState::Roll { .. }
                    | CatState::PawSwat { .. }
                    | CatState::Meow { .. }
            )
        {
            if let Some(is_shake) = self.gesture.feed(pos, self.time, self.pos) {
                self.idle_timer = 0.0;
                if is_shake {
                    self.state = CatState::Dizzy {
                        timer: 0.0,
                        duration: 3.4,
                        base_yaw: self.yaw,
                    };
                } else {
                    self.state = CatState::Purr {
                        timer: 0.0,
                        duration: 2.6,
                        base_yaw: self.yaw,
                    };
                }
            }
        }
    }

    pub fn on_left_down(&mut self) {
        self.left_down = true;
        self.drag_start = self.cursor;
        self.on_click(PawSide::Left);
    }

    pub fn on_left_up(&mut self) {
        self.left_down = false;
        self.dragging_yarn = false;
    }

    pub fn on_click(&mut self, side: PawSide) {
        self.idle_timer = 0.0;
        if matches!(self.state, CatState::Dizzy { .. }) {
            return;
        }
        if matches!(self.state, CatState::PawSwat { .. }) {
            self.pending_swat = Some(side);
            return;
        }
        let duration = match side {
            PawSide::Both => 0.68,
            _ => 0.58,
        };
        self.state = CatState::PawSwat {
            side,
            timer: 0.0,
            duration,
        };
    }

    pub fn on_volume_key(&mut self, loud: bool) {
        self.idle_timer = 0.0;
        if matches!(self.state, CatState::Dizzy { .. }) {
            return;
        }
        self.state = CatState::Meow {
            timer: 0.0,
            duration: 1.15,
            loud,
        };
    }

    pub fn set_system_loading(&mut self, loading: bool) {
        self.system_loading = loading;
        if loading {
            if matches!(
                self.state,
                CatState::Idle | CatState::Sit | CatState::LieDown | CatState::Sleep
            ) {
                self.state = CatState::Loading;
            }
        } else if matches!(self.state, CatState::Loading) {
            self.state = CatState::Idle;
            self.idle_timer = 0.0;
        }
    }

    pub fn on_wheel(&mut self, delta: i32) {
        self.idle_timer = 0.0;
        if matches!(self.state, CatState::Dizzy { .. }) {
            return;
        }
        let dir = if delta <= 0 { 1.0 } else { -1.0 };
        let boost = (delta.abs() as f32 / 120.0).clamp(0.6, 2.5);

        match &mut self.state {
            CatState::Roll {
                turns,
                target_turns,
                speed,
                finishing,
                ..
            } => {
                *finishing = false;
                *speed = (*speed + dir * 0.85 * boost).clamp(-3.0, 3.0);
                if speed.abs() < 1.3 {
                    *speed = dir * 1.3;
                }
                let next_goal = if dir > 0.0 {
                    (*turns + 0.85).ceil().max(*target_turns)
                } else {
                    (*turns - 0.85).floor().min(*target_turns)
                };
                *target_turns = next_goal;
            }
            _ => {
                self.state = CatState::Roll {
                    turns: 0.0,
                    target_turns: dir,
                    speed: dir * (1.45 * boost).clamp(1.35, 2.4),
                    curl: 0.0,
                    finishing: false,
                };
            }
        }
    }

    pub fn is_sleeping(&self) -> bool {
        matches!(self.state, CatState::Sleep) && self.sleep_blend > 0.92 && self.yarn_alpha < 0.02
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.05);
        self.time += dt;

        if let Some(last) = self.cursor_hist.back() {
            if self.time - last.time > 0.06 {
                self.cursor_vel = self.cursor_vel.scale(0.82);
            }
        }

        let target_yarn_alpha = if self.dragging_yarn { 1.0 } else { 0.0 };
        self.yarn_alpha = lerp(self.yarn_alpha, target_yarn_alpha, exp_alpha(12.0, dt));
        if self.yarn_alpha > 0.01 {
            let rel = self.cursor.sub(self.pos);
            let max_r = 78.0 * self.scale.min(1.35);
            let clamped = if rel.len() > max_r {
                rel.normalized().scale(max_r)
            } else {
                rel
            };
            self.yarn_offset = self.yarn_offset.lerp(clamped, exp_alpha(22.0, dt));
        }

        match &mut self.state {
            CatState::PawSwat {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    if let Some(next_side) = self.pending_swat.take() {
                        let d = if next_side == PawSide::Both { 0.68 } else { 0.58 };
                        self.state = CatState::PawSwat {
                            side: next_side,
                            timer: 0.0,
                            duration: d,
                        };
                    } else {
                        self.state = CatState::Idle;
                    }
                }
            }
            CatState::Roll {
                turns,
                target_turns,
                speed,
                curl,
                finishing,
            } => {
                if !*finishing {
                    let remaining = *target_turns - *turns;
                    let dir = if remaining >= 0.0 { 1.0 } else { -1.0 };
                    let desired_speed = if remaining.abs() < 0.48 {
                        dir * (0.55 + remaining.abs() * 2.0)
                    } else {
                        dir * speed.abs().clamp(1.35, 2.8)
                    };
                    *speed = lerp(*speed, desired_speed, exp_alpha(8.5, dt));

                    // Smooth visible curl-in wind-up BEFORE peak spin speed so the tail visibly
                    // tucks under the belly instead of vanishing in 3 frames!
                    let near_end = remaining.abs() < 0.34;
                    let target_curl = if near_end {
                        smoothstep(0.0, 0.34, remaining.abs()) * 0.80 + 0.20
                    } else {
                        1.0
                    };
                    *curl = lerp(*curl, target_curl, exp_alpha(11.5, dt));

                    // Gently ease angular spin speed in while curling up
                    let spin_ramp = 0.28 + 0.72 * smoothstep(0.0, 0.78, *curl);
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
                    // Graceful uncurl so you clearly see the tail unfurl smoothly as the cat lands
                    *curl = lerp(*curl, 0.0, exp_alpha(8.5, dt));
                    if *curl < 0.025 {
                        self.state = CatState::Idle;
                    }
                }
            }
            CatState::WakeStretch { timer, duration } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = CatState::Idle;
                }
            }
            CatState::Purr {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = CatState::Idle;
                }
            }
            CatState::Dizzy {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = CatState::Idle;
                }
            }
            CatState::Meow {
                timer, duration, ..
            } => {
                *timer += dt;
                if *timer >= *duration {
                    self.state = CatState::Idle;
                }
            }
            _ => {}
        }

        let reach = if self.dragging_yarn {
            38.0 * self.scale
        } else {
            52.0 * self.scale
        };
        let to_cursor = self.cursor.sub(self.pos);
        let dist_to_cursor = to_cursor.len();
        let can_move = !matches!(
            self.state,
            CatState::Dizzy { .. } | CatState::Purr { .. } | CatState::WakeStretch { .. }
        ) && !(matches!(self.state, CatState::Sleep) && self.sleep_blend > 0.60);

        let prev_vel = self.vel;
        let prev_yaw = self.yaw;
        let mut turned_yaw = false;
        if can_move {
            let lead_pos = self.cursor.add(self.cursor_vel.scale(0.065));
            let to_lead = lead_pos.sub(self.pos);
            let dist = to_lead.len();

            if dist > reach * 0.92 {
                let dir = to_lead.normalized();
                let target_pos = lead_pos.sub(dir.scale(reach));
                let follow_rate = if self.dragging_yarn {
                    14.5
                } else if dist > 200.0 {
                    16.5
                } else {
                    12.5
                };
                let desired_vel = target_pos.sub(self.pos).scale(follow_rate);
                let blend = exp_alpha(20.0, dt);
                self.vel = self.vel.lerp(desired_vel, blend);
                self.pos = self.pos.add(self.vel.scale(dt));

                let desired_yaw = to_lead.y.atan2(to_lead.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 18.0, dt);
                turned_yaw = true;
            } else if dist < reach * 0.48 && self.cursor_vel.len() > 75.0 && !self.dragging_yarn {
                let away = self.pos.sub(self.cursor).normalized();
                let backup_vel = away.scale(125.0);
                self.vel = self.vel.lerp(backup_vel, exp_alpha(14.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));
            } else {
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(14.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                // Actively track orbiting / lateral cursor motion while close with real pivot stepping!
                if dist_to_cursor > 8.0 {
                    let desired_yaw = to_cursor.y.atan2(to_cursor.x);
                    let angle_err = wrap_angle(desired_yaw - self.yaw).abs();
                    if self.dragging_yarn
                        || matches!(self.state, CatState::PawSwat { .. })
                        || self.cursor_vel.len() > 14.0
                        || (matches!(self.state, CatState::Idle) && angle_err > 0.22)
                    {
                        let turn_omega = if self.dragging_yarn
                            || matches!(self.state, CatState::PawSwat { .. })
                        {
                            15.0
                        } else {
                            9.8
                        };
                        damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, turn_omega, dt);
                        turned_yaw = true;
                    } else if self.idle_timer > 0.45 && matches!(self.state, CatState::Loading) {
                        let sin_y = self.yaw.sin();
                        if sin_y < 0.45 {
                            let preferred = if self.yaw.cos() >= 0.0 { 0.72 } else { PI - 0.72 };
                            damp_angle(&mut self.yaw, &mut self.yaw_vel, preferred, 4.2, dt);
                            turned_yaw = true;
                        }
                    }
                } else if self.idle_timer > 0.45 && matches!(self.state, CatState::Loading) {
                    // Only turn toward viewer during Loading so the forehead spinner is readable;
                    // Idle / Sit / LieDown / Sleep stay at whatever 360° angle the cat stopped at!
                    let sin_y = self.yaw.sin();
                    if sin_y < 0.45 {
                        let preferred = if self.yaw.cos() >= 0.0 { 0.72 } else { PI - 0.72 };
                        damp_angle(&mut self.yaw, &mut self.yaw_vel, preferred, 4.2, dt);
                        turned_yaw = true;
                    }
                }
            }
        } else {
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(10.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
        }

        // Always decay yaw_vel when not actively turning so pivot stepping can NEVER get stuck!
        if !turned_yaw {
            self.yaw_vel *= (-14.0 * dt).exp();
            if self.yaw_vel.abs() < 0.02 {
                self.yaw_vel = 0.0;
            }
        }
        let actual_yaw_rate = wrap_angle(self.yaw - prev_yaw).abs() / dt;

        let speed = self.vel.len();

        if matches!(
            self.state,
            CatState::Idle
                | CatState::Walk
                | CatState::Trot
                | CatState::Run
                | CatState::Sit
                | CatState::LieDown
                | CatState::Sleep
                | CatState::Loading
        ) {
            let moving = match self.state {
                CatState::Walk | CatState::Trot | CatState::Run => speed > 16.0,
                _ => speed > 32.0,
            };

            if moving {
                self.idle_timer = 0.0;
                // 3-tier speed hysteresis: Walk -> Brisk Trot (replaces mid-speed Run!) -> Full Run
                self.state = match self.state {
                    CatState::Run if speed > 410.0 => CatState::Run,
                    CatState::Run => CatState::Trot,
                    CatState::Trot if speed > 520.0 => CatState::Run,
                    CatState::Trot if speed > 160.0 => CatState::Trot,
                    CatState::Trot => CatState::Walk,
                    _ if speed > 520.0 => CatState::Run,
                    _ if speed > 210.0 => CatState::Trot,
                    _ => CatState::Walk,
                };
            } else if self.system_loading && !self.dragging_yarn {
                self.state = CatState::Loading;
            } else {
                self.idle_timer += dt;
                if matches!(
                    self.state,
                    CatState::Walk | CatState::Trot | CatState::Run | CatState::Loading
                ) {
                    self.state = CatState::Idle;
                }
                if !self.dragging_yarn {
                    if self.idle_timer >= 3.9 {
                        if !matches!(self.state, CatState::Sleep) {
                            self.wake_accum = 0.0;
                        }
                        self.state = CatState::Sleep;
                    } else if self.idle_timer >= 2.5 {
                        self.state = CatState::LieDown;
                    } else if self.idle_timer >= 1.1 {
                        self.state = CatState::Sit;
                    }
                }
            }
        }

        // Advance gait phase for Walk, Trot, Run, in-place Pivot stepping, and tight-circle Purr/Dizzy
        let mut purr_walk = 0.0_f32;
        let mut dizzy_run = 0.0_f32;
        let mut target_pivot = 0.0_f32;
        match self.state {
            CatState::Idle => {
                // Real in-place pivot stepping driven strictly by ACTUAL rotation rate (zero endless marching!)
                if actual_yaw_rate > 0.45 {
                    self.pivot_hold = 0.16;
                    self.idle_timer = 0.0;
                }
                if self.pivot_hold > 0.0 {
                    self.pivot_hold = (self.pivot_hold - dt).max(0.0);
                    target_pivot = (actual_yaw_rate / 1.5).clamp(0.45, 1.0);
                    self.gait_phase = (self.gait_phase
                        + dt * (actual_yaw_rate * 0.72).clamp(2.2, 4.0))
                        % 1.0;
                }
            }
            CatState::Walk => {
                self.gait_phase = (self.gait_phase + dt * (speed / 52.0).clamp(1.2, 3.0)) % 1.0;
            }
            CatState::Trot => {
                self.gait_phase = (self.gait_phase + dt * (speed / 72.0).clamp(2.3, 4.4)) % 1.0;
            }
            CatState::Run => {
                self.gait_phase = (self.gait_phase + dt * (speed / 108.0).clamp(3.2, 5.4)) % 1.0;
            }
            CatState::Purr {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.86, 1.0, u));
                purr_walk = env * 0.92;
                self.gait_phase = (self.gait_phase + dt * (2.2 * env + 0.35)) % 1.0;
            }
            CatState::Dizzy {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                if u < 0.42 {
                    let chase_u = u / 0.42;
                    dizzy_run = smoothstep(0.0, 0.15, chase_u);
                    self.gait_phase = (self.gait_phase + dt * (2.6 + chase_u * 3.8)) % 1.0;
                }
            }
            _ => {}
        }

        self.pivot_blend = lerp(self.pivot_blend, target_pivot, exp_alpha(10.0, dt));
        let target_walk = if matches!(self.state, CatState::Walk) {
            1.0
        } else {
            purr_walk
        };
        let target_trot = if matches!(self.state, CatState::Trot) {
            1.0
        } else {
            0.0
        };
        let target_run = if matches!(self.state, CatState::Run) {
            1.0
        } else {
            dizzy_run
        };
        let lie_u = if matches!(self.state, CatState::LieDown) {
            ((self.idle_timer - 2.5) / 1.4).clamp(0.0, 1.0)
        } else if matches!(self.state, CatState::Sleep) {
            1.0
        } else {
            0.0
        };
        let wake_u = if let CatState::WakeStretch { timer, duration } = self.state {
            Some((timer / duration).clamp(0.0, 1.0))
        } else {
            None
        };
        let target_sit = if matches!(self.state, CatState::Sit | CatState::Loading) {
            1.0
        } else if matches!(self.state, CatState::LieDown) {
            1.0 - smoothstep(0.0, 0.42, lie_u)
        } else {
            0.0
        };
        let target_lie = if matches!(self.state, CatState::Sleep) {
            1.0
        } else if let Some(wu) = wake_u {
            1.0 - smoothstep(0.0, 0.30, wu)
        } else if matches!(self.state, CatState::LieDown) {
            smoothstep(0.0, 0.48, lie_u)
        } else {
            0.0
        };
        let target_sleep = if matches!(self.state, CatState::Sleep) {
            1.0
        } else if let Some(wu) = wake_u {
            1.0 - smoothstep(0.0, 0.22, wu)
        } else if matches!(self.state, CatState::LieDown) {
            smoothstep(0.46, 0.98, lie_u)
        } else {
            0.0
        };
        // Sleepy slow blink near the end of Sit, heavy drooping lids in LieDown,
        // and groggy-wake -> blissful-stretch squint during WakeStretch!
        let target_drowsy = if matches!(self.state, CatState::Sleep) {
            1.0
        } else if let Some(wu) = wake_u {
            // Beat 1: groggy wake; Beat 2-3: smooth transition into blissful happy eyes at peak stretch
            let groggy = (1.0 - smoothstep(0.0, 0.24, wu)) * 0.65;
            let pre_squint =
                smoothstep(0.32, 0.45, wu) * (1.0 - smoothstep(0.72, 0.84, wu)) * 0.45;
            groggy.max(pre_squint)
        } else if matches!(self.state, CatState::LieDown) {
            smoothstep(0.32, 0.90, lie_u)
        } else if matches!(self.state, CatState::Sit) && self.idle_timer > 2.02 && self.idle_timer < 2.40 {
            (((self.idle_timer - 2.02) / 0.38) * PI).sin() * 0.65
        } else {
            0.0
        };
        let target_loading = if matches!(self.state, CatState::Loading) { 1.0 } else { 0.0 };

        let b = exp_alpha(8.5, dt);
        self.walk_blend = lerp(self.walk_blend, target_walk, b);
        self.trot_blend = lerp(self.trot_blend, target_trot, b);
        self.run_blend = lerp(self.run_blend, target_run, b);
        self.sit_blend = lerp(
            self.sit_blend,
            target_sit,
            exp_alpha(if target_sit > 0.5 { 6.5 } else { 11.0 }, dt),
        );
        self.lie_blend = lerp(
            self.lie_blend,
            target_lie,
            exp_alpha(if target_lie > self.lie_blend { 6.8 } else { 14.0 }, dt),
        );
        self.sleep_blend = lerp(
            self.sleep_blend,
            target_sleep,
            exp_alpha(if target_sleep > self.sleep_blend { 6.0 } else { 15.0 }, dt),
        );
        self.drowsy_blend = lerp(
            self.drowsy_blend,
            target_drowsy,
            exp_alpha(if target_drowsy > self.drowsy_blend { 9.0 } else { 18.0 }, dt),
        );
        self.loading_blend = lerp(self.loading_blend, target_loading, exp_alpha(9.0, dt));

        // Ultra-soft cascaded tail wave phases & ribbon springs (base -> mid -> tip)
        let locomotion_energy =
            (self.walk_blend * 0.35 + self.trot_blend * 0.65 + self.run_blend).clamp(0.0, 1.0);
        let wave_freq = lerp(1.15, 2.75, locomotion_energy);
        self.tail_phase = (self.tail_phase + dt * wave_freq) % (2.0 * PI * 100.0);
        self.tail_tip_phase = (self.tail_tip_phase + dt * (wave_freq * 0.58)) % (2.0 * PI * 100.0);

        let tail_target = (-self.yaw_vel * 0.14).clamp(-0.62, 0.62);
        damp_spring(&mut self.tail_sway, &mut self.tail_sway_vel, tail_target, 4.2, dt);
        damp_spring(
            &mut self.tail_mid_lag,
            &mut self.tail_mid_lag_vel,
            self.tail_sway * 1.18,
            3.1,
            dt,
        );
        damp_spring(
            &mut self.tail_tip_lag,
            &mut self.tail_tip_lag_vel,
            self.tail_mid_lag * 1.22,
            2.3,
            dt,
        );
        // Natural casual tail lift: lazily drifts between relaxed mid-arc and curious high-arc
        // (no longer locked stiffly straight up!)
        let lazy_lift_wander = 0.60
            + 0.24 * (self.tail_phase * 0.37).sin()
            + 0.14 * (self.tail_tip_phase * 0.23 + 1.3).cos();
        let desired_tail_lift = if matches!(self.state, CatState::Purr { .. } | CatState::Meow { .. }) {
            0.96
        } else if self.run_blend > 0.4 {
            0.34
        } else if self.trot_blend > 0.4 {
            0.48 + 0.12 * (self.tail_phase * 0.41).sin()
        } else if self.sleep_blend > 0.4 || self.lie_blend > 0.4 || self.sit_blend > 0.4 {
            0.05
        } else if self.walk_blend > 0.4 {
            (lazy_lift_wander * 0.92).clamp(0.36, 0.88)
        } else {
            lazy_lift_wander.clamp(0.38, 0.94)
        };
        damp_spring(&mut self.tail_lift, &mut self.tail_lift_vel, desired_tail_lift, 3.2, dt);

        let accel = self.vel.sub(prev_vel).scale(1.0 / dt);
        let forward = Vec2::new(self.yaw.cos(), self.yaw.sin());
        let fwd_accel = (accel.x * forward.x + accel.y * forward.y) * 0.00048;
        damp_spring(
            &mut self.body_lean,
            &mut self.body_lean_vel,
            fwd_accel.clamp(-0.34, 0.30),
            12.0,
            dt,
        );
        // Natural C-curve spine bend into turns while walking, trotting, running, or pivoting!
        let target_turn_bend = (self.yaw_vel * 1.15).clamp(-6.5, 6.5);
        self.turn_bend = lerp(self.turn_bend, target_turn_bend, exp_alpha(11.0, dt));

        let target_head_rel = if matches!(self.state, CatState::Meow { .. }) {
            // Gently turn head slightly toward the viewer during Meow so the cute fanged face is clearly visible!
            let viewer_angle = PI * 0.5;
            wrap_angle(viewer_angle - self.yaw).clamp(-0.75, 0.75)
        } else if matches!(self.state, CatState::Sleep | CatState::LieDown) {
            // Gently tuck head inward into the curled loaf as it drifts off to sleep
            0.34 * self.sleep_blend
        } else if dist_to_cursor > 6.0
            && !matches!(
                self.state,
                CatState::Purr { .. } | CatState::Dizzy { .. }
            )
        {
            let cursor_angle = to_cursor.y.atan2(to_cursor.x);
            wrap_angle(cursor_angle - self.yaw).clamp(-1.05, 1.05)
        } else {
            0.0
        };
        damp_spring(
            &mut self.head_yaw_rel,
            &mut self.head_yaw_vel,
            target_head_rel,
            13.0,
            dt,
        );

        let target_head_pitch = match self.state {
            CatState::Meow { timer, duration, .. } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                (u * PI).sin() * 0.28
            }
            CatState::WakeStretch { timer, duration } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // Gently lift chin while chest lowers during the bow stretch for an organic S-curve!
                smoothstep(0.24, 0.50, u) * (1.0 - smoothstep(0.72, 0.94, u)) * 0.22
            }
            CatState::Sit | CatState::Loading => 0.08,
            CatState::LieDown | CatState::Sleep => -0.06 * self.sleep_blend,
            _ => 0.0,
        };
        self.head_pitch = lerp(self.head_pitch, target_head_pitch, exp_alpha(10.0, dt));

        let target_head_tilt = if matches!(self.state, CatState::Loading) {
            0.22 + (self.time * 1.4).sin() * 0.08
        } else if matches!(self.state, CatState::LieDown | CatState::Sleep) {
            0.12 * self.sleep_blend
        } else {
            0.0
        };
        self.head_tilt_roll = lerp(self.head_tilt_roll, target_head_tilt, exp_alpha(7.0, dt));

        self.blink_timer += dt;
        if self.blink_timer > self.next_blink + 0.12 {
            self.blink_timer = 0.0;
            let hash = ((self.time * 13.37).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            self.next_blink = 2.4 + hash * 2.8;
        }
    }

    pub fn evaluate_pose(&self) -> CatRigPose {
        let t = self.time;
        let breath = (t * 2.4).sin();

        let mut total_yaw = self.yaw;
        let mut orbit_offset = Vec3::default();
        let mut spine_turn_curve =
            self.turn_bend * (1.0 - self.sleep_blend) * (1.0 - self.sit_blend * 0.7);
        let mut somersault_pitch = 0.0;
        let mut flop_roll = 0.0;
        let mut jump_y = 0.0;
        let mut roll_blend = 0.0;
        // 4-beat staggered organic WakeStretch wave channels (paw -> chest -> pelvis -> tail + peak hold)
        let mut stretch_paw = 0.0_f32;
        let mut stretch_chest = 0.0_f32;
        let mut stretch_pelvis = 0.0_f32;
        let mut stretch_tail = 0.0_f32;
        let mut stretch_peak = 0.0_f32;
        let mut chest_rear_up = 0.0;
        let mut body_pitch_extra = 0.0;
        let mut flop_kick = 0.0_f32;

        let mut fx_zzz = smoothstep(0.84, 1.0, self.sleep_blend);
        let mut fx_hearts = 0.0;
        let mut fx_purr = 0.0;
        let mut fx_stars = 0.0;
        let mut fx_meow = None;
        let mut fx_impact_l = None;
        let mut fx_impact_r = None;
        let mut mouth_open = 0.0;
        let mut eye_mode = if self.sleep_blend > 0.86 || self.drowsy_blend > 0.90 {
            EyeMode::Sleep
        } else if self.drowsy_blend > 0.06 {
            EyeMode::Drowsy(self.drowsy_blend)
        } else if self.blink_timer > self.next_blink && !matches!(self.state, CatState::LieDown) {
            EyeMode::Blink
        } else {
            EyeMode::Open
        };

        let mut paw_swat_l = (0.0_f32, 0.0_f32);
        let mut paw_swat_r = (0.0_f32, 0.0_f32);
        let mut swat_lunge_x = 0.0_f32;
        let mut swat_pelvis_drop = 0.0_f32;
        let mut swat_tail_balance = 0.0_f32;
        let mut swat_tail_side = 0.0_f32;
        let mut swat_tail_snap_up = 0.0_f32;
        let mut swat_body_roll = 0.0_f32;

        // Compute exact local reach to land paw strike near the cursor dot (with cat sitting comfortably further back!)
        let cursor_dist_px = self.cursor.sub(self.pos).len();
        let strike_reach_x = (cursor_dist_px / (self.scale * 1.15)).clamp(24.0, 38.0);

        // Exact 16-frame Paw Swat gesture matching the user's reference video:
        // Fr 1-2: prep | Fr 3-5: wide diagonal out-and-up wind-up + opposite tail counterbalance
        // Fr 6: whip inward | Fr 7-10: low centerline slam + tail shoots straight up + 3 spaced short yellow dashes
        // Fr 11-16: smooth slide back to standing
        let mut swat_whip_l = 0.0_f32;
        let mut swat_whip_r = 0.0_f32;

        match self.state {
            CatState::PawSwat {
                side,
                timer,
                duration,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // Wind-up peaks across Frames 4-5 (u ~ 0.24..0.38), whips through Fr 6 (0.38..0.46)
                let windup = if u < 0.28 {
                    smoothstep(0.0, 0.28, u)
                } else if u < 0.45 {
                    1.0 - smoothstep(0.28, 0.45, u)
                } else {
                    0.0
                };
                // Mid-air inward whip peak right at Frame 6 (u ~ 0.40)
                let whip = if u > 0.30 && u < 0.50 {
                    ((u - 0.30) / 0.20 * PI).sin()
                } else {
                    0.0
                };
                // Crisp slam at Frame 7 (u = 0.46), holds grounded Fr 7-10 (0.46..0.68), slides back Fr 11-16
                let strike = if u < 0.38 {
                    0.0
                } else if u < 0.47 {
                    smoothstep(0.38, 0.47, u)
                } else if u < 0.68 {
                    1.0
                } else {
                    1.0 - smoothstep(0.68, 1.0, u)
                };

                match side {
                    PawSide::Left => {
                        paw_swat_l = (windup, strike);
                        swat_whip_l = whip;
                        chest_rear_up = windup * 6.5 - strike * 5.2;
                        swat_pelvis_drop = windup * 1.5 + strike * 2.2;
                        swat_lunge_x = -windup * 1.8 + strike * 3.2;
                        body_pitch_extra = windup * 0.20 - strike * 0.22;
                        // Lean gently away from raised left paw (-1), tail swings to opposite side (+1)
                        swat_body_roll = windup * 0.18 - strike * 0.08;
                        swat_tail_side = windup * 0.58;
                        swat_tail_snap_up = strike;
                    }
                    PawSide::Right => {
                        paw_swat_r = (windup, strike);
                        swat_whip_r = whip;
                        chest_rear_up = windup * 6.5 - strike * 5.2;
                        swat_pelvis_drop = windup * 1.5 + strike * 2.2;
                        swat_lunge_x = -windup * 1.8 + strike * 3.2;
                        body_pitch_extra = windup * 0.20 - strike * 0.22;
                        swat_body_roll = -windup * 0.18 + strike * 0.08;
                        swat_tail_side = -windup * 0.58;
                        swat_tail_snap_up = strike;
                    }
                    PawSide::Both => {
                        paw_swat_l = (windup * 1.15, strike * 1.05);
                        paw_swat_r = (windup * 1.15, strike * 1.05);
                        swat_whip_l = whip;
                        swat_whip_r = whip;
                        chest_rear_up = windup * 15.0 - strike * 6.2;
                        swat_pelvis_drop = windup * 3.8 + strike * 2.8;
                        swat_lunge_x = -windup * 3.8 + strike * 4.2;
                        jump_y = windup * 2.8;
                        body_pitch_extra = windup * 0.50 - strike * 0.26;
                        swat_tail_balance = windup * 0.75;
                        swat_tail_snap_up = strike;
                    }
                }

                // 3 spaced short yellow impact dashes placed further outward away from the cat!
                if u > 0.45 && u < 0.80 {
                    let imp_alpha = 1.0 - ((u - 0.45) / 0.35);
                    let imp_x = strike_reach_x + 5.5;
                    match side {
                        PawSide::Left => {
                            fx_impact_l = Some((Vec3::new(imp_x, 3.5, -1.6), imp_alpha));
                        }
                        PawSide::Right => {
                            fx_impact_r = Some((Vec3::new(imp_x, 3.5, 1.6), imp_alpha));
                        }
                        PawSide::Both => {
                            fx_impact_l = Some((Vec3::new(imp_x, 3.5, 0.0), imp_alpha));
                        }
                    }
                }
            }
            CatState::Roll { turns, curl, .. } => {
                let frac = turns.rem_euclid(1.0);
                somersault_pitch = -turns * 2.0 * PI;
                jump_y = (frac * PI).sin() * 3.8 * curl;
                roll_blend = curl;
                eye_mode = EyeMode::Open;
                fx_zzz = 0.0;
            }
            CatState::Purr {
                timer,
                duration,
                base_yaw,
            } => {
                // Walk/trot happily in a real tight 360° circle (NOT spinning like a frozen statue!)
                let u = (timer / duration).clamp(0.0, 1.0);
                let theta = smoothstep(0.0, 1.0, u) * 2.0 * PI;
                let r_env = (u * PI).sin().powf(0.5);
                let radius = 15.0 * r_env;
                let ang = base_yaw + theta;
                // Orbit around a circle center offset to the cat's right so the cat walks smoothly tangent!
                let center_x = -base_yaw.sin() * radius;
                let center_z = base_yaw.cos() * radius;
                orbit_offset = Vec3::new(
                    center_x + ang.sin() * radius,
                    0.0,
                    center_z - ang.cos() * radius,
                );
                total_yaw = ang;
                spine_turn_curve = r_env * 4.8; // Spine bends gracefully into the circle
                let env = (u * PI).sin().clamp(0.0, 1.0);
                fx_hearts = env;
                fx_purr = env;
                eye_mode = EyeMode::Happy;
                fx_zzz = 0.0;
            }
            CatState::Dizzy {
                timer,
                duration,
                base_yaw,
            } => {
                // Run/chase tail in an accelerating tight circle -> lose balance & flop onto side/back!
                let u = (timer / duration).clamp(0.0, 1.0);
                if u < 0.42 {
                    let chase_u = u / 0.42;
                    let theta = chase_u * chase_u * 4.5 * PI; // 2.25 accelerating tight loops
                    let r_env = smoothstep(0.0, 0.15, chase_u);
                    let radius = 17.5 * r_env;
                    let ang = base_yaw + theta;
                    let center_x = -base_yaw.sin() * radius;
                    let center_z = base_yaw.cos() * radius;
                    orbit_offset = Vec3::new(
                        center_x + ang.sin() * radius,
                        0.0,
                        center_z - ang.cos() * radius,
                    );
                    total_yaw = ang;
                    spine_turn_curve = r_env * 6.5; // Tightly curved chasing its own tail!
                } else if u < 0.85 {
                    let end_theta = 4.5 * PI;
                    let fall_u = smoothstep(0.42, 0.56, u);
                    // Slide gently back toward center as it flops sideways
                    let radius = 17.5 * (1.0 - fall_u * 0.65);
                    let ang = base_yaw + end_theta;
                    let center_x = -base_yaw.sin() * radius;
                    let center_z = base_yaw.cos() * radius;
                    orbit_offset = Vec3::new(
                        center_x + ang.sin() * radius,
                        0.0,
                        center_z - ang.cos() * radius,
                    );
                    total_yaw = ang;
                    flop_roll = fall_u * (PI * 0.48);
                    flop_kick = fall_u;
                } else {
                    let end_theta = 4.5 * PI;
                    let rec_u = smoothstep(0.85, 1.0, u);
                    let radius = 17.5 * 0.35 * (1.0 - rec_u);
                    let ang = base_yaw + end_theta;
                    let center_x = -base_yaw.sin() * radius;
                    let center_z = base_yaw.cos() * radius;
                    orbit_offset = Vec3::new(
                        center_x + ang.sin() * radius,
                        0.0,
                        center_z - ang.cos() * radius,
                    );
                    total_yaw = ang;
                    flop_roll = (1.0 - rec_u) * (PI * 0.48);
                }
                fx_stars = smoothstep(0.32, 0.50, u) * (1.0 - smoothstep(0.84, 1.0, u));
                eye_mode = EyeMode::Dizzy;
                mouth_open = fx_stars * 0.35;
                fx_zzz = 0.0;
            }
            CatState::Meow {
                timer,
                duration,
                loud,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.14, u) * (1.0 - smoothstep(0.76, 1.0, u));
                let jitter = 0.85 + 0.15 * (t * 24.0).sin();
                mouth_open = env * jitter * if loud { 0.95 } else { 0.55 };
                chest_rear_up = env * 3.0;
                eye_mode = if env > 0.35 && loud {
                    EyeMode::Happy
                } else {
                    EyeMode::Open
                };
                fx_meow = Some((env, loud));
                fx_zzz = 0.0;
            }
            CatState::WakeStretch { timer, duration } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // Organic 4-beat feline wave:
                // 1) Front paws slide forward first -> 2) Chest sinks & spine elongates ->
                // 3) Pelvis rises high & tail curls over back -> 4) Peak bliss hold -> staggered stand-up!
                stretch_paw = smoothstep(0.18, 0.44, u) * (1.0 - smoothstep(0.76, 0.96, u));
                stretch_chest = smoothstep(0.24, 0.50, u) * (1.0 - smoothstep(0.72, 0.94, u));
                stretch_pelvis = smoothstep(0.28, 0.54, u) * (1.0 - smoothstep(0.68, 0.90, u));
                stretch_tail = smoothstep(0.32, 0.58, u) * (1.0 - smoothstep(0.70, 0.95, u));
                stretch_peak = smoothstep(0.44, 0.54, u) * (1.0 - smoothstep(0.68, 0.78, u));
                if stretch_peak > 0.52 {
                    // Blissful satisfied curved eyes during peak stretch!
                    eye_mode = EyeMode::Happy;
                } else if u > 0.88 && u < 0.95 {
                    // Natural relaxed finishing blink after standing back up
                    eye_mode = EyeMode::Blink;
                }
                fx_zzz = 0.0;
            }
            CatState::Loading => {
                fx_zzz = 0.0;
            }
            _ => {}
        }

        if self.dragging_yarn && !matches!(self.state, CatState::PawSwat { .. }) {
            let bat = (t * 9.0).sin().max(0.0);
            paw_swat_l.1 = paw_swat_l.1.max(bat * 0.55);
            paw_swat_r.1 = paw_swat_r.1.max((1.0 - bat) * 0.35);
        }

        let walk_bob = (self.walk_blend * 1.6 + self.pivot_blend * 1.4)
            * (self.gait_phase * 4.0 * PI).sin().abs();
        let trot_bob = self.trot_blend * (self.gait_phase * 2.0 * PI).sin().abs() * 2.7;
        // Authentic feline bounding gallop (matching the 12-frame Run blueprint):
        // g=0.0 (Frame 1/12): coiled/gathered spring; g=0.5 (Frame 6): fully stretched low gallop!
        let run_extend = 0.5 - 0.5 * (self.gait_phase * 2.0 * PI).cos();
        let run_hop = self.run_blend * (1.8 + (self.gait_phase * 4.0 * PI - 0.6).sin().max(0.0) * 3.8);
        let run_pitch_wave = self.run_blend * (self.gait_phase * 2.0 * PI - 0.9).sin() * 0.16;
        let body_stretch = lerp(
            1.0 + self.trot_blend * 0.10 + self.walk_blend * 0.03,
            lerp(0.70, 1.34, run_extend),
            self.run_blend,
        );
        let sit = self.sit_blend;
        let lie = self.lie_blend;
        let sleep = self.sleep_blend;
        let rest_floor = (sit + lie + sleep).clamp(0.0, 1.0);

        // During Run, torso lowers sleekly into a low racing crouch (~16.5) with arched gathered spine!
        // During LieDown (Sphinx), chest & pelvis settle neatly onto the floor before curling into Sleep!
        // Subtle organic muscle-tension breath pulse during peak stretch hold!
        let stretch_pulse = (t * 9.5).sin() * 0.45 * stretch_peak;

        let pelvis_y = lerp(20.6, 11.4, sit);
        let pelvis_y = lerp(pelvis_y, 9.6, lie);
        let pelvis_y = lerp(pelvis_y, 9.2, sleep);
        let pelvis_y = lerp(pelvis_y, 27.6 + stretch_pulse * 0.8, stretch_pelvis);
        let pelvis_y = lerp(pelvis_y, lerp(16.8, 15.2, run_extend), self.run_blend);
        let pelvis_y = (lerp(pelvis_y, 13.0, roll_blend) - swat_pelvis_drop)
            .max(8.2)
            + walk_bob * 0.55
            + trot_bob * 0.75
            + run_hop
            + jump_y;

        let chest_y = lerp(19.6, 22.8, sit);
        let chest_y = lerp(chest_y, 10.6, lie);
        let chest_y = lerp(chest_y, 9.6, sleep);
        let chest_y = lerp(chest_y, 10.2 - stretch_pulse * 0.5, stretch_chest);
        let chest_y = lerp(chest_y, lerp(15.6, 17.4, run_extend), self.run_blend);
        let chest_y = (lerp(chest_y, 15.0, roll_blend) + chest_rear_up).max(9.0)
            + breath * (0.45 + sleep * 0.55)
            + walk_bob
            + trot_bob
            + run_hop
            + jump_y;

        let catwalk_sway = (self.gait_phase * 2.0 * PI).sin()
            * (self.walk_blend * 1.8 + self.trot_blend * 2.4)
            * (1.0 - roll_blend);
        let track_lean_z = self.head_yaw_rel.sin() * 4.2 * (1.0 - lie) * (1.0 - sleep) * (1.0 - roll_blend);

        let half_len = 13.2
            * body_stretch
            * (1.0 + 0.24 * stretch_chest + stretch_pulse * 0.015)
            * lerp(1.0, 0.56, sit)
            * lerp(1.0, 0.86, lie * (1.0 - sleep))
            * lerp(1.0, 0.70, sleep)
            * lerp(1.0, 0.50, roll_blend);
        let curl_z = sleep * 6.8;

        let p0 = Vec3::new(
            -half_len + swat_lunge_x * 0.35,
            pelvis_y,
            -curl_z * 0.42 + spine_turn_curve * 0.45 - catwalk_sway * 0.6,
        );
        let p4 = Vec3::new(
            half_len + swat_lunge_x,
            chest_y,
            curl_z * 0.34 + spine_turn_curve * 0.55 + catwalk_sway * 0.5 + track_lean_z * 0.55,
        );
        // Subtle natural feline back dip at mid-spine; deepens gracefully into a concave bow during stretch!
        let run_arch = self.run_blend * (1.0 - run_extend) * 3.2;
        let mid_y = (pelvis_y + chest_y) * 0.5
            - lerp(0.5, -2.5, sit)
            - stretch_chest * 3.2
            + lie * 0.6
            + sleep * 0.8
            + run_arch
            + roll_blend * 9.5;
        let p2 = Vec3::new(
            -roll_blend * 2.5,
            mid_y,
            -curl_z * 0.22 - spine_turn_curve * 0.25 + catwalk_sway * 0.2,
        );
        let p1 = p0.lerp(p2, 0.5).add(Vec3::new(-roll_blend * 2.8, roll_blend * 3.8, 0.0));
        let p3 = p2.lerp(p4, 0.5).add(Vec3::new(roll_blend * 2.2, roll_blend * 3.5, 0.0));

        let spine_local = [p0, p1, p2, p3, p4];
        // Sleeker waist with rounded rump & chest; plumps softly into a cozy loaf when lying/sleeping
        let loaf_plump = lie * 0.55 + sleep * 0.75;
        let spine_radii = [
            lerp(10.0 + loaf_plump * 0.6, 9.6, roll_blend),
            lerp(9.7 + loaf_plump * 0.8, 10.4, roll_blend),
            lerp(9.5 + loaf_plump * 0.9, 10.6, roll_blend),
            lerp(10.1 + loaf_plump * 0.7, 10.4, roll_blend),
            lerp(9.9 + loaf_plump * 0.4, 9.6, roll_blend),
        ];

        // Proud head rising cleanly above the chest; during WakeStretch glides forward & nestles
        // low near the outstretched arms so head -> concave spine -> high rump forms a seamless S-curve!
        let head_x_off = lerp(lerp(5.8, 2.8, sit), 4.6, lie);
        let head_x_off = lerp(head_x_off, 3.4, sleep) + 3.4 * stretch_chest;
        let head_y_off = lerp(lerp(11.6, 12.6, sit), 9.2, lie);
        let head_y_off = lerp(head_y_off, 4.8, sleep);
        let head_y_off = lerp(head_y_off, 7.2, stretch_chest);
        let head_stand = Vec3::new(
            half_len + swat_lunge_x + head_x_off,
            chest_y + head_y_off + breath * 0.3,
            curl_z * 0.72 + spine_turn_curve * 0.9 + track_lean_z,
        );
        let head_roll_pos = Vec3::new(6.8, 12.2 + jump_y, 0.0);
        let head_local = head_stand.lerp(head_roll_pos, roll_blend);

        let head_rx = lerp(15.8, 13.6, roll_blend);
        let head_ry = lerp(14.0, 13.0, roll_blend);

        // Wider & slightly shorter cute chubby cat ears!
        // Maine Coon gets tall, majestic lynx-tipped ears (+4.4 height with pointed tufts)!
        let is_mc = self.coat == Coat::MaineCoon;
        let mc_ear_h = if is_mc { 4.4 } else { 0.0 };
        let mc_ear_w = if is_mc { 0.8 } else { 0.0 };
        let ear_twitch = if (t * 0.9).sin() > 0.96 && sleep < 0.5 {
            (t * 28.0).sin() * 0.15
        } else {
            0.0
        };
        let ear_sweep = -self.run_blend * (0.08 + run_extend * 0.24)
            - self.trot_blend * 0.08
            - sleep * 0.06
            - stretch_peak * 0.18;
        let ear_radii = [
            lerp(6.4 + mc_ear_w * 0.5, 4.4, roll_blend),
            lerp(4.9 + mc_ear_w * 0.3, 3.3, roll_blend),
            lerp(3.2, 2.0, roll_blend),
            lerp(if is_mc { 1.15 } else { 1.55 }, 1.0, roll_blend),
        ];

        let make_ear = |side: f32| -> [Vec3; 4] {
            let s = side;
            let stand_pts = [
                Vec3::new(1.0, 9.4, s * (7.6 + mc_ear_w * 0.4)),
                Vec3::new(0.4 + ear_sweep * 2.0, 15.2 + mc_ear_h * 0.25 - sleep * 0.5, s * (8.9 + mc_ear_w * 0.7)),
                Vec3::new(-0.2 + ear_sweep * 4.0, 20.4 + mc_ear_h * 0.60 - sleep * 0.9, s * (9.2 + mc_ear_w * 1.1 + ear_twitch * 2.5)),
                Vec3::new(-0.8 + ear_sweep * 5.8, 24.2 + mc_ear_h - sleep * 1.2, s * (8.9 + mc_ear_w * 1.6 + ear_twitch * 3.8)),
            ];
            let roll_pts = [
                Vec3::new(-1.0, 8.0, s * 5.2),
                Vec3::new(-4.8, 11.8, s * 5.8),
                Vec3::new(-8.6, 13.4, s * 5.6),
                Vec3::new(-11.8, 13.6, s * 5.0),
            ];
            let yaw_rel = self.head_yaw_rel * (1.0 - roll_blend);
            let tilt = self.head_tilt_roll * (1.0 - roll_blend);
            [
                head_local.add(stand_pts[0].lerp(roll_pts[0], roll_blend).rotate_x(tilt).rotate_y(yaw_rel)),
                head_local.add(stand_pts[1].lerp(roll_pts[1], roll_blend).rotate_x(tilt).rotate_y(yaw_rel)),
                head_local.add(stand_pts[2].lerp(roll_pts[2], roll_blend).rotate_x(tilt).rotate_y(yaw_rel)),
                head_local.add(stand_pts[3].lerp(roll_pts[3], roll_blend).rotate_x(tilt).rotate_y(yaw_rel)),
            ]
        };
        let ear_l_local = make_ear(-1.0);
        let ear_r_local = make_ear(1.0);

        // Natural 3-tier forward gaits: 4-beat Walk -> diagonal 2-beat Trot -> real feline bounding Run!
        // Run offsets (0=FL, 1=FR, 2=BL, 3=BR):
        // At g=0.0 (Frame 1/12): front paws gathered BACK (-1) & hind paws gathered FORWARD (+1) meeting under belly!
        // At g=0.45 (Frame 5-6): front paws reach FAR FORWARD (+1) & hind paws drive FAR BACK (-1) in full stretch!
        let walk_offsets = [0.75_f32, 0.25, 0.00, 0.50];
        let trot_offsets = [0.00_f32, 0.50, 0.50, 0.00];
        let run_offsets = [0.00_f32, 0.08, 0.46, 0.54];

        let mut legs_local = [LegPose::default(); 4];
        for i in 0..4 {
            let is_front = i < 2;
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };

            let shoulder = if is_front {
                Vec3::new(half_len - 1.2, chest_y - 2.2, side * 5.8 + spine_turn_curve * 0.4)
            } else {
                Vec3::new(-half_len + 1.6, pelvis_y - 1.6, side * 6.0 + spine_turn_curve * 0.35)
            };

            let w_ph = (self.gait_phase + walk_offsets[i]) % 1.0;
            let w_swing = 0.38;
            let (w_stride, w_lift) = if w_ph < w_swing {
                let u = w_ph / w_swing;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                let u = (w_ph - w_swing) / (1.0 - w_swing);
                (lerp(1.0, -1.0, u), 0.0)
            };

            // Brisk Trot (快走): snappy 50/50 diagonal stride, crisp grounded rhythm without leaping
            let t_ph = (self.gait_phase + trot_offsets[i]) % 1.0;
            let t_swing = 0.48;
            let (t_stride, t_lift) = if t_ph < t_swing {
                let u = t_ph / t_swing;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                let u = (t_ph - t_swing) / (1.0 - t_swing);
                (lerp(1.0, -1.0, u), 0.0)
            };

            let r_ph = (self.gait_phase + run_offsets[i]) % 1.0;
            let r_swing = 0.50;
            let (r_stride, r_lift) = if r_ph < r_swing {
                // Airborne forward reach (-1 -> +1)
                let u = r_ph / r_swing;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                // Grounded power push-off (+1 -> -1)
                let u = (r_ph - r_swing) / (1.0 - r_swing);
                (lerp(1.0, -1.0, u), 0.0)
            };

            let stride_scale_w = if is_front { 8.2 } else { 8.4 };
            let stride_scale_t = if is_front { 11.2 } else { 11.2 };
            let stride_scale_r = if is_front { 16.5 } else { 15.0 };
            let lift_scale_w = if is_front { 4.8 } else { 5.2 };
            let lift_scale_t = if is_front { 6.2 } else { 6.4 };
            let lift_scale_r = if is_front { 6.8 } else { 6.2 };

            let yaw_sign = if self.yaw_vel.abs() > 0.05 {
                self.yaw_vel.signum()
            } else {
                1.0
            };
            let walk_dx = w_stride * stride_scale_w * self.walk_blend
                + w_stride * 5.2 * self.pivot_blend;
            let walk_dy = w_lift * lift_scale_w * self.walk_blend
                + w_lift * 6.0 * self.pivot_blend;
            let pivot_dz = w_stride
                * 4.0
                * self.pivot_blend
                * yaw_sign
                * if is_front { 1.0 } else { -1.0 };

            let trot_dx = t_stride * stride_scale_t * self.trot_blend;
            let trot_dy = t_lift * lift_scale_t * self.trot_blend;

            // Slight forward bias on front gallop reach & inward gather on hind gallop coil
            let run_dx = (r_stride * stride_scale_r + if is_front { 2.0 } else { -1.5 }) * self.run_blend;
            let run_dy = r_lift * lift_scale_r * self.run_blend;
            // Subtle braking brace when decelerating hard
            let brake_brace = if is_front {
                (-self.body_lean).max(0.0) * 5.2
            } else {
                0.0
            };

            let mut paw = if is_front {
                let base_x = half_len
                    + swat_lunge_x * 0.4
                    + lerp(1.5, 4.0, sit)
                    + brake_brace
                    + walk_dx
                    + trot_dx
                    + run_dx;
                let base_y = 3.5 + walk_dy + trot_dy + run_dy + run_hop * 0.45 + jump_y * 0.6;
                let base_z = side * lerp(6.2, 4.8, sit) + spine_turn_curve * 0.4 + pivot_dz;
                Vec3::new(base_x, base_y, base_z)
            } else {
                // Real digitigrade cat hind paw: sits neatly forward under the haunch
                let base_x = -half_len + lerp(1.2, 4.5, sit) + walk_dx + trot_dx + run_dx;
                let base_y = 3.5 + walk_dy + trot_dy + run_dy + run_hop * 0.45 + jump_y * 0.6;
                let base_z = side * lerp(6.3, 7.6, sit) + spine_turn_curve * 0.35 + pivot_dz;
                Vec3::new(base_x, base_y, base_z)
            };

            if stretch_paw > 0.01 || stretch_pelvis > 0.01 {
                // Organic staggered stretch: front paws slide far forward flat on floor FIRST;
                // hind legs brace cleanly under the elevated hips!
                if is_front {
                    let stretch_pos = Vec3::new(half_len + 14.5, 3.3, side * 4.0);
                    paw = paw.lerp(stretch_pos, stretch_paw);
                } else {
                    let stretch_pos = Vec3::new(-half_len - 1.5, 3.5, side * 5.8);
                    paw = paw.lerp(stretch_pos, stretch_pelvis);
                }
            }

            // Splay all four paws playfully upward into the air when flopped during Dizzy!
            if flop_kick > 0.05 {
                let kick = (t * 11.0 + i as f32 * 1.6).sin() * 2.5 * flop_kick;
                let splay_pos = Vec3::new(
                    if is_front { half_len + 4.0 } else { -half_len - 4.0 },
                    20.5 + kick,
                    side * 12.5,
                );
                paw = paw.lerp(splay_pos, flop_kick);
            }

            if lie > 0.01 {
                // Sphinx loaf: front paws tuck neatly in front of/under chest; hind legs fold snugly
                let lie_paw = if is_front {
                    Vec3::new(half_len + 3.6, 3.8, side * 4.6)
                } else {
                    Vec3::new(-half_len + 3.8, 3.8, side * 6.4)
                };
                paw = paw.lerp(lie_paw, lie);
            }
            if sleep > 0.01 {
                let sleep_paw = if is_front {
                    Vec3::new(half_len + 2.0, 3.9, side * 4.0 + curl_z * 0.55)
                } else {
                    Vec3::new(-half_len + 3.6, 3.9, side * 5.6 - curl_z * 0.22)
                };
                paw = paw.lerp(sleep_paw, sleep);
            }
            if roll_blend > 0.01 {
                let tuck_paw = Vec3::new(
                    if is_front { 2.0 } else { -2.5 },
                    10.8 + jump_y,
                    side * 3.5,
                );
                paw = paw.lerp(tuck_paw, roll_blend);
            }

            if is_front {
                // Taller, graceful front legs emerging cleanly from high chest socket down to y=3.5!
                // During WakeStretch, tighten bone lengths to reach distance and drop elbow toward floor
                // so the outstretched front legs glide straight & sleek along the ground!
                let mut l1 = 8.4;
                let mut l2 = 8.4;
                let mut bend_dir = Vec3::new(-1.0, 0.2, side * 0.1);
                if stretch_paw > 0.01 {
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_stretch = (reach_dist * 0.515).max(8.4);
                    l1 = lerp(l1, tight_stretch, stretch_paw);
                    l2 = lerp(l2, tight_stretch, stretch_paw);
                    bend_dir = bend_dir.lerp(Vec3::new(0.0, -1.0, side * 0.08), stretch_paw);
                }
                let (windup, strike) = if side < 0.0 { paw_swat_l } else { paw_swat_r };
                let whip = if side < 0.0 { swat_whip_l } else { swat_whip_r };
                let mut paw_tip_dir = Vec3::new(2.8, -0.3, 0.0);
                if windup > 0.001 || strike > 0.001 || whip > 0.001 {
                    let w_clamped = windup.clamp(0.0, 1.0);
                    let s_clamped = strike.clamp(0.0, 1.0);
                    // Straight, sleek ~40-deg diagonal cat-arm reach matching user's exact reference image!
                    let windup_pos = Vec3::new(
                        half_len + 2.5,
                        chest_y + 11.5 + windup * 2.0,
                        side * 27.5,
                    );
                    let strike_pos = Vec3::new(
                        strike_reach_x,
                        3.3,
                        side * 1.4,
                    );
                    let mut swat_pos = paw
                        .lerp(windup_pos, w_clamped)
                        .lerp(strike_pos, s_clamped);
                    if whip > 0.001 {
                        let mid_arc = Vec3::new(
                            lerp(half_len + 6.0, strike_reach_x, 0.50),
                            chest_y + 3.0,
                            side * 16.0,
                        );
                        swat_pos = swat_pos.lerp(mid_arc, whip * 0.50);
                    }
                    paw = swat_pos;
                    // Keep bone length tight (~51.5% of reach distance) so the arm extends sleekly & straight
                    // diagonally upward with ONLY a gentle natural curve (zero 90-deg crab-claw L-hook!)
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_len = (reach_dist * 0.515).max(8.4);
                    let swat_blend = (w_clamped + whip * 0.6 + s_clamped).clamp(0.0, 1.0);
                    l1 = lerp(l1, tight_len, swat_blend);
                    l2 = lerp(l2, tight_len, swat_blend);

                    let wave_bend = Vec3::new(-0.15, -0.95, side * 0.25);
                    bend_dir = bend_dir.lerp(wave_bend, w_clamped * (1.0 - s_clamped));

                    // Point the paw tip outward along the raised arm during wind-up (exact cyan tip in image!)
                    let wave_tip = Vec3::new(0.5, 0.8, side * 4.2);
                    paw_tip_dir = paw_tip_dir.lerp(wave_tip, w_clamped * (1.0 - s_clamped));
                }

                let knee = solve_two_bone_ik(shoulder, paw, l1, l2, bend_dir);
                let knee = knee.lerp(Vec3::new(0.0, 12.5 + jump_y, side * 3.8), roll_blend);
                let paw_tip = paw.add(paw_tip_dir.scale((1.0 - roll_blend) * (1.0 - flop_kick * 0.6)));
                legs_local[i] = LegPose {
                    shoulder: shoulder.lerp(Vec3::new(0.0, 14.0 + jump_y, side * 4.0), roll_blend),
                    knee,
                    hock: None,
                    paw,
                    paw_tip,
                    radius: lerp(3.95, 3.4, roll_blend),
                };
            } else {
                // Tall, graceful 4-node REAL FELINE HIND LEG matching the screenshot's red/cyan bone chain:
                // Hip (y~19) -> Stifle/Knee (y~12.8) -> Backward-angled Hock/Ankle (y~8.6) -> Forward Paw!
                let stride_total = walk_dx + trot_dx + run_dx;
                let lift_total = walk_dy + trot_dy + run_dy;
                let hip = Vec3::new(
                    -half_len + 1.4,
                    pelvis_y - 1.4,
                    side * 6.0 + spine_turn_curve * 0.35,
                );
                let stifle = Vec3::new(
                    hip.x + lerp(2.8, 6.2, sit) + stride_total * 0.32,
                    (hip.y - lerp(6.0, 1.4, sit) + lift_total * 0.42).max(6.8),
                    hip.z,
                );
                let hock_bend = Vec3::new(-1.0, 0.20, side * 0.06);
                let mut hock = solve_two_bone_ik(stifle, paw, 7.6, 7.2, hock_bend);
                if sit > 0.01 {
                    let sit_hock = Vec3::new(hip.x - 3.2, 4.2, hip.z);
                    hock = hock.lerp(sit_hock, sit * 0.90);
                }
                let stifle_final = stifle.lerp(Vec3::new(0.0, 12.8 + jump_y, side * 3.8), roll_blend);
                let hock_final = hock.lerp(Vec3::new(-1.5, 11.4 + jump_y, side * 3.8), roll_blend);
                let paw_fwd = lerp(2.8, 0.0, roll_blend) * (1.0 - flop_kick * 0.6);
                let paw_tip = paw.add(Vec3::new(paw_fwd, -0.3 * (1.0 - roll_blend), 0.0));

                legs_local[i] = LegPose {
                    shoulder: hip.lerp(Vec3::new(0.0, 14.0 + jump_y, side * 4.0), roll_blend),
                    knee: stifle_final,
                    hock: Some(hock_final),
                    paw,
                    paw_tip,
                    radius: lerp(3.85, 3.4, roll_blend),
                };
            }
        }

        // GRACEFUL 12-SEGMENT FELINE S-CURVE TAIL matching the purple 12-dot bone blueprint!
        // Emerges right from the rump joint -> sweeps smoothly back & tall upright (as high as ears!) ->
        // curves gently forward/inward at the sleek tip like a happy cat!
        let mut tail_local = [Vec3::default(); 12];
        let tail_root_stand = Vec3::new(
            -half_len + 0.4 + swat_lunge_x * 0.3,
            pelvis_y + 0.4,
            -curl_z * 0.42 + spine_turn_curve * 0.45,
        );
        let tail_root_belly = Vec3::new(-8.2, 11.6 + jump_y, 0.0);
        tail_local[0] = tail_root_stand.lerp(tail_root_belly, roll_blend);
        // Smooth tail wrap progress from flat Sit -> sweeping LieDown -> snugly tucked Sleep!
        let tail_wrap = smoothstep(0.08, 1.0, lie * 0.38 + sleep * 0.62);
        let seg_len = lerp(lerp(4.25, 2.75, tail_wrap), 3.35, roll_blend);
        let sleep_still = (1.0 - tail_wrap).clamp(0.0, 1.0);

        for i in 1..12 {
            let frac = i as f32 / 11.0;
            let flex = frac * frac;

            // Spontaneous, relaxed feline tail sway (non-repeating multi-harmonic S-waves!)
            // Smoothly damps to 0 as the tail wraps around the body for LieDown -> Sleep (100% motionless!)
            let slow_drift = ((self.tail_phase * 0.43).sin() * 0.42
                + (self.tail_phase * 0.19 + 2.1).cos() * 0.30)
                * sleep_still;
            let primary_wave = (self.tail_phase * 0.92 - frac * 3.5).sin()
                * (0.14 + flex * 0.56)
                * sleep_still;
            let gentle_tip = (self.tail_tip_phase * 1.15 - frac * 4.8 + 0.7).sin()
                * flex
                * 0.34
                * sleep_still;
            // Fluid lateral counterbalance whip during Run (flowing side-to-side S-ribbon)
            let run_side_whip = ((self.tail_phase * 1.35 - frac * 3.6).sin() * (0.10 + flex * 0.42)
                + (self.gait_phase * 2.0 * PI - frac * 2.9).cos() * flex * 0.24)
                * self.run_blend
                * sleep_still;

            let spring_bend = if frac < 0.5 {
                lerp(self.tail_sway, self.tail_mid_lag, frac * 2.0) * (0.42 + frac * 0.85)
            } else {
                lerp(self.tail_mid_lag, self.tail_tip_lag, (frac - 0.5) * 2.0) * (0.88 + flex * 0.65)
            } * sleep_still;

            // While sitting, tail rests calmly out back with a gentle natural curve along the floor
            let sit_calm = sit * (1.0 - tail_wrap);
            let sit_curl = sit_calm * smoothstep(0.15, 1.0, frac) * 0.38
                + spine_turn_curve * 0.08 * frac * sleep_still;

            let awake_side = ((spring_bend
                + slow_drift * (0.25 + frac * 0.75)
                + primary_wave
                + gentle_tip
                + run_side_whip)
                * (1.0 - sit_calm * 0.82)
                + sit_curl)
                * (1.0 - swat_tail_snap_up * 0.85)
                + swat_tail_side * (0.35 + frac * 0.75);
            // Continuous sweeping wrap around the flank -> tucked snugly against paws & body, 100% still!
            let sleep_side = 1.30 + frac * 2.35;
            let normal_side = lerp(awake_side, sleep_side, tail_wrap);

            // Relaxed organic vertical tail curve:
            // - Awake: supple tip gently drifts organically instead of poking stiffly upright
            // - Running: fluid horizontal-flowing traveling wave synced to the gallop stride
            // - Sit -> LieDown -> Sleep: glides smoothly onto the floor and wraps flat without lifting
            let tip_wander = ((self.tail_tip_phase * 0.52 - frac * 3.1).sin() * 0.55 - 0.18) * sleep_still;
            let relaxed_arc = 0.08
                + smoothstep(0.0, 0.58, frac) * 1.15
                + smoothstep(0.62, 1.0, frac) * tip_wander;
            let snap_up_arc = lerp(0.85, 1.56, smoothstep(0.0, 0.45, frac));
            let gallop_wave = (self.gait_phase * 2.0 * PI - frac * 2.65).sin();
            let run_flow = (self.tail_phase * 1.05 - frac * 3.2).cos();
            let run_arc = 0.26
                + gallop_wave * (0.12 + flex * 0.30)
                + run_flow * (0.06 + flex * 0.16)
                + flex * 0.16;
            let sit_floor_arc = lerp(-0.45, 0.0, smoothstep(0.0, 0.45, frac));
            let stretch_tail_arc = lerp(1.05, 2.25, smoothstep(0.0, 0.80, frac));
            let base_arc = lerp(relaxed_arc, run_arc, self.run_blend);
            let base_arc = lerp(base_arc, sit_floor_arc, rest_floor);
            let base_arc = lerp(base_arc, stretch_tail_arc, stretch_tail);
            let base_arc = lerp(base_arc, snap_up_arc, swat_tail_snap_up);
            let soft_bob_ripple =
                (self.tail_phase * 0.85 - frac * 3.2).cos() * (0.09 + flex * 0.22) * sleep_still * (1.0 - rest_floor * 0.85);
            let lift_now = if rest_floor > 0.45 || swat_tail_snap_up > 0.3 || stretch_tail > 0.3 {
                1.0
            } else {
                let base_lift = (self.tail_lift - swat_tail_balance * 0.65).clamp(0.04, 1.02);
                lerp(base_lift, 1.0, self.run_blend.max(rest_floor).max(stretch_tail))
            };
            let awake_pitch = base_arc * lift_now * (1.0 - flop_kick * 0.85)
                + soft_bob_ripple * (1.0 - self.run_blend * 0.30);
            let sleep_pitch = lerp(-0.34, 0.0, smoothstep(0.0, 0.42, frac));
            let normal_pitch = lerp(awake_pitch, sleep_pitch, tail_wrap);

            // True IN-PLANE (z ~ 0) BELLY COIL during Roll!
            // Smoothly sweeps under the rump & traces cleanly around the belly perimeter with ZERO 1-frame snap!
            let tip_first = smoothstep(0.0, 0.85, roll_blend * 1.18 - (1.0 - frac) * 0.16);
            let belly_pitch = -1.35 - (i as f32) * 0.30;
            let belly_side = 0.08 * (frac * PI).sin();

            let pitch = lerp(normal_pitch, belly_pitch, tip_first);
            let side_bend = lerp(normal_side, belly_side, tip_first);

            let dx = -pitch.cos() * side_bend.cos() * seg_len;
            let dy = pitch.sin() * seg_len;
            let dz = side_bend.sin() * seg_len;

            let mut p = tail_local[i - 1].add(Vec3::new(dx, dy, dz));
            // Smooth continuous floor-clamp transition during Roll (eliminates the old 0.72 1-frame pop!)
            let floor_y = lerp(4.0, -24.0, smoothstep(0.18, 0.78, roll_blend));
            if p.y < floor_y {
                p.y = floor_y;
            }
            tail_local[i] = p;
        }

        let pitch = self.body_lean + body_pitch_extra + run_pitch_wave + somersault_pitch;
        let total_roll = flop_roll + swat_body_roll;
        let pivot = Vec3::new(0.0, lerp(14.0, 15.2 + jump_y, roll_blend), 0.0);

        let xform = |p: Vec3| -> Vec3 {
            let mut q = p.sub(pivot);
            if pitch.abs() > 1e-4 {
                q = q.rotate_z(pitch);
            }
            if total_roll.abs() > 1e-4 {
                q = q.rotate_x(total_roll);
            }
            q.add(pivot).rotate_y(total_yaw).add(orbit_offset)
        };

        let mut spine = [Vec3::default(); 5];
        for i in 0..5 {
            spine[i] = xform(spine_local[i]);
        }
        let head = xform(head_local);
        let mut ear_l = [Vec3::default(); 4];
        let mut ear_r = [Vec3::default(); 4];
        for i in 0..4 {
            ear_l[i] = xform(ear_l_local[i]);
            ear_r[i] = xform(ear_r_local[i]);
        }
        let mut legs = [LegPose::default(); 4];
        for i in 0..4 {
            legs[i] = LegPose {
                shoulder: xform(legs_local[i].shoulder),
                knee: xform(legs_local[i].knee),
                hock: legs_local[i].hock.map(&xform),
                paw: xform(legs_local[i].paw),
                paw_tip: xform(legs_local[i].paw_tip),
                radius: legs_local[i].radius,
            };
        }
        let mut tail = [Vec3::default(); 12];
        for i in 0..12 {
            tail[i] = xform(tail_local[i]);
        }

        let fx_impact_l_world = fx_impact_l.map(|(p, a)| (xform(p), a));
        let fx_impact_r_world = fx_impact_r.map(|(p, a)| (xform(p), a));

        let to_cur = self.cursor.sub(self.pos);
        let eye_look = if to_cur.len() > 8.0 {
            let n = to_cur.normalized();
            Vec2::new(n.x * 0.92, n.y * 0.55)
        } else {
            Vec2::default()
        };

        let shadow_scale = (1.0 - (run_hop + jump_y) * 0.015).clamp(0.65, 1.15);
        let fx_yarn = if self.yarn_alpha > 0.02 {
            Some((self.yarn_offset, self.yarn_angle, self.yarn_alpha))
        } else {
            None
        };

        CatRigPose {
            spine,
            spine_radii,
            head,
            head_rx,
            head_ry,
            head_yaw: wrap_angle(total_yaw + self.head_yaw_rel * (1.0 - roll_blend)),
            head_pitch: self.head_pitch + somersault_pitch - roll_blend * 0.55,
            head_roll: total_roll + self.head_tilt_roll * (1.0 - roll_blend),
            ear_l,
            ear_r,
            ear_radii,
            legs,
            tail,
            eye_mode,
            eye_look,
            mouth_open,
            fx_phase: t,
            fx_zzz,
            fx_hearts,
            fx_purr,
            fx_stars,
            fx_loading: self.loading_blend,
            fx_meow,
            fx_impact_l: fx_impact_l_world,
            fx_impact_r: fx_impact_r_world,
            fx_yarn,
            shadow_scale,
            body_stretch,
            roll_blend,
            sleep_blend: sleep,
        }
    }
}
