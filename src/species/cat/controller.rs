use std::collections::VecDeque;
use std::f32::consts::PI;

use crate::math::{damp_angle, damp_spring, exp_alpha, lerp, smoothstep, wrap_angle, Vec2};

use super::gesture::GestureDetector;
use super::{CatState, Coat, DragStyle, PawSide, SCALE_LARGE};
use crate::species::appearance::AppearanceConfig;
use crate::species::SoundCue;

struct CursorSample {
    pos: Vec2,
    time: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SkidMark {
    pub(super) world_pos: Vec2,
    pub(super) dir: Vec2,
    pub(super) age: f32,
    pub(super) duration: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ScratchNode {
    pub(super) world_pos: Vec2,
    pub(super) perp: Vec2,
    pub(super) age: f32,
    pub(super) duration: f32,
    pub(super) stroke_id: u32,
    pub(super) node_id: u32,
}

/// Physical world-space cardboard paper shred sprayed out from the planted front claws during Cardboard drag.
#[derive(Clone, Copy, Debug)]
pub(super) struct CardboardCrumb {
    pub(super) world_pos: Vec2,
    pub(super) vel: Vec2,
    pub(super) z: f32,
    pub(super) vz: f32,
    pub(super) angle: f32,
    pub(super) ang_vel: f32,
    pub(super) size: f32,
    pub(super) color_kind: u8,
    pub(super) age: f32,
    pub(super) duration: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct FootStep {
    pub(super) start_x: f32,
    pub(super) start_z: f32,
    pub(super) target_x: f32,
    pub(super) target_z: f32,
    pub(super) timer: f32,
    pub(super) duration: f32,
}

/// Ideal resting local XZ foot stance (order: FL, FR, BL, BR).
pub(super) fn rest_foot_local(idx: usize) -> (f32, f32) {
    let is_front = idx < 2;
    let side = if idx % 2 == 0 { -1.0 } else { 1.0 };
    if is_front {
        (14.7, side * 6.2)
    } else {
        (-12.0, side * 6.3)
    }
}

/// Transforms a local XZ foot offset into world XZ relative to the cat center.
pub(super) fn rest_foot_world(idx: usize, yaw: f32) -> (f32, f32) {
    let (lx, lz) = rest_foot_local(idx);
    let (s, c) = yaw.sin_cos();
    (lx * c - lz * s, lx * s + lz * c)
}

pub struct CatController {
    pub pos: Vec2,
    pub vel: Vec2,
    pub cursor: Vec2,
    pub cursor_vel: Vec2,
    cursor_hist: VecDeque<CursorSample>,

    pub yaw: f32,
    pub(super) yaw_vel: f32,
    pub head_yaw_rel: f32,
    head_yaw_vel: f32,
    pub head_pitch: f32,
    pub head_tilt_roll: f32,

    pub state: CatState,
    pub time: f32,
    pub(super) idle_timer: f32,
    pub(super) gait_phase: f32,
    pub(super) blink_timer: f32,
    pub(super) next_blink: f32,

    pub(super) sit_blend: f32,
    pub(super) lie_blend: f32,
    pub(super) sleep_blend: f32,
    pub(super) drowsy_blend: f32,
    pub(super) trot_blend: f32,
    pub(super) run_blend: f32,
    pub(super) walk_blend: f32,
    pub(super) loading_blend: f32,

    // Smooth integrated tail wave phase + 3-stage cascaded soft ribbon springs
    pub(super) tail_phase: f32,
    pub(super) tail_tip_phase: f32,
    pub(super) tail_sway: f32,
    tail_sway_vel: f32,
    pub(super) tail_mid_lag: f32,
    tail_mid_lag_vel: f32,
    pub(super) tail_tip_lag: f32,
    tail_tip_lag_vel: f32,
    pub(super) tail_lift: f32,
    tail_lift_vel: f32,

    pub(super) body_lean: f32,
    body_lean_vel: f32,
    pub(super) turn_bend: f32,

    // World-space foot pinning for authentic zero-slip in-place feline turning!
    turning_in_place: bool,
    pub(super) foot_world: [(f32, f32); 4],
    pub(super) foot_step: [Option<FootStep>; 4],
    pub(super) foot_pin_blend: f32,
    wake_accum: f32,

    // Push-yarn / Cardboard-scratch interactive drag state
    left_down: bool,
    drag_start: Vec2,
    pub(super) dragging_yarn: bool,
    pub drag_style: DragStyle,
    pub(super) yarn_alpha: f32,
    pub(super) yarn_angle: f32,
    pub(super) scratch_drag_blend: f32,
    pub(crate) scratch_rake_phase: f32,
    pub(crate) scratch_motion: f32,
    scratch_stroke_id: u32,
    scratch_next_node_id: u32,
    scratch_drag_dir: Vec2,
    scratch_sound_cd: f32,
    pub(super) scratch_nodes: Vec<ScratchNode>,
    pub(super) cardboard_crumbs: Vec<CardboardCrumb>,

    pub system_loading: bool,

    pub coat: Coat,
    pub appearance: AppearanceConfig,
    pub scale: f32,
    pub paused: bool,
    pub show_dot: bool,
    pub show_bones: bool,

    // Skid claw marks & vertical upward pounce leap
    pub(super) skids: Vec<SkidMark>,
    skid_cooldown: f32,
    pub(super) skid_brake_timer: f32,
    leap_cooldown: f32,
    prev_cursor_vel_y: f32,

    pub(super) pending_sound: Option<SoundCue>,

    gesture: GestureDetector,
    pending_swat: Option<PawSide>,
}

impl CatController {
    pub fn new(start_pos: Vec2) -> Self {
        let init_yaw = 0.55_f32;
        let foot_world = [
            rest_foot_world(0, init_yaw),
            rest_foot_world(1, init_yaw),
            rest_foot_world(2, init_yaw),
            rest_foot_world(3, init_yaw),
        ];
        Self {
            pos: start_pos.add(Vec2::new(-64.0, -20.0)),
            vel: Vec2::default(),
            cursor: start_pos,
            cursor_vel: Vec2::default(),
            cursor_hist: VecDeque::with_capacity(32),
            yaw: init_yaw,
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
            turning_in_place: false,
            foot_world,
            foot_step: [None; 4],
            foot_pin_blend: 0.0,
            wake_accum: 0.0,
            left_down: false,
            drag_start: start_pos,
            dragging_yarn: false,
            drag_style: DragStyle::YarnBall,
            yarn_alpha: 0.0,
            yarn_angle: 0.0,
            scratch_drag_blend: 0.0,
            scratch_rake_phase: 0.0,
            scratch_motion: 0.0,
            scratch_stroke_id: 0,
            scratch_next_node_id: 0,
            scratch_drag_dir: Vec2::new(-1.0, 0.0),
            scratch_sound_cd: 0.0,
            scratch_nodes: Vec::with_capacity(120),
            cardboard_crumbs: Vec::with_capacity(48),
            system_loading: false,
            coat: Coat::Black,
            appearance: AppearanceConfig::default(),
            scale: SCALE_LARGE,
            paused: false,
            show_dot: true,
            show_bones: false,
            skids: Vec::with_capacity(6),
            skid_cooldown: 0.0,
            skid_brake_timer: 0.0,
            leap_cooldown: 0.0,
            prev_cursor_vel_y: 0.0,
            pending_sound: None,
            gesture: GestureDetector::new(),
            pending_swat: None,
        }
    }

    #[cfg(test)]
    pub fn reset_stance(&mut self, yaw: f32) {
        self.yaw = yaw;
        self.yaw_vel = 0.0;
        self.foot_step = [None; 4];
        self.foot_pin_blend = 1.0;
        for i in 0..4 {
            self.foot_world[i] = rest_foot_world(i, yaw);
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
                self.scratch_stroke_id = self.scratch_stroke_id.wrapping_add(1);
                let init_dir = pos.sub(self.drag_start).normalized();
                if init_dir.len() > 0.1 {
                    self.scratch_drag_dir = init_dir;
                }
                if self.drag_style == DragStyle::Cardboard {
                    let perp = Vec2::new(-self.scratch_drag_dir.y, self.scratch_drag_dir.x);
                    if self.scratch_nodes.len() >= 120 {
                        self.scratch_nodes.remove(0);
                    }
                    let id0 = self.scratch_next_node_id;
                    self.scratch_next_node_id = self.scratch_next_node_id.wrapping_add(1);
                    self.scratch_nodes.push(ScratchNode {
                        world_pos: self.drag_start,
                        perp,
                        age: 0.0,
                        duration: 1.85,
                        stroke_id: self.scratch_stroke_id,
                        node_id: id0,
                    });
                    if self.scratch_nodes.len() >= 120 {
                        self.scratch_nodes.remove(0);
                    }
                    let id1 = self.scratch_next_node_id;
                    self.scratch_next_node_id = self.scratch_next_node_id.wrapping_add(1);
                    self.scratch_nodes.push(ScratchNode {
                        world_pos: pos,
                        perp,
                        age: 0.0,
                        duration: 1.85,
                        stroke_id: self.scratch_stroke_id,
                        node_id: id1,
                    });
                }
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
                let dlen = delta.len();
                let dir_sign = if delta.x.abs() >= delta.y.abs() {
                    delta.x.signum()
                } else {
                    delta.y.signum()
                };
                self.yarn_angle += dlen * 0.055 * if dir_sign == 0.0 { 1.0 } else { dir_sign };

                // Cardboard mode: record the EXACT curved track of the cursor directly (4 px resolution!)
                if self.drag_style == DragStyle::Cardboard {
                    let same_stroke_last = self
                        .scratch_nodes
                        .last()
                        .filter(|n| n.stroke_id == self.scratch_stroke_id)
                        .copied();
                    match same_stroke_last {
                        None => {
                            let perp = Vec2::new(-self.scratch_drag_dir.y, self.scratch_drag_dir.x);
                            let nid = self.scratch_next_node_id;
                            self.scratch_next_node_id = self.scratch_next_node_id.wrapping_add(1);
                            self.scratch_nodes.push(ScratchNode {
                                world_pos: pos,
                                perp,
                                age: 0.0,
                                duration: 1.85,
                                stroke_id: self.scratch_stroke_id,
                                node_id: nid,
                            });
                        }
                        Some(prev) => {
                            let step_vec = pos.sub(prev.world_pos);
                            let step_len = step_vec.len();
                            if step_len >= 4.0 {
                                let dir = step_vec.scale(1.0 / step_len);
                                self.scratch_drag_dir = self
                                    .scratch_drag_dir
                                    .lerp(dir, 0.42)
                                    .normalized();
                                let mut perp = Vec2::new(-dir.y, dir.x);
                                if perp.x * prev.perp.x + perp.y * prev.perp.y < 0.0 {
                                    perp = Vec2::new(-perp.x, -perp.y);
                                }
                                let smooth_perp = prev.perp.lerp(perp, 0.70).normalized();
                                if self.scratch_nodes.len() >= 120 {
                                    self.scratch_nodes.remove(0);
                                }
                                let nid = self.scratch_next_node_id;
                                self.scratch_next_node_id = self.scratch_next_node_id.wrapping_add(1);
                                self.scratch_nodes.push(ScratchNode {
                                    world_pos: pos,
                                    perp: smooth_perp,
                                    age: 0.0,
                                    duration: 1.85,
                                    stroke_id: self.scratch_stroke_id,
                                    node_id: nid,
                                });
                                // Spray cute physical cardboard paper shreds out from the planted front claws!
                                // Spawned in true world space -> pops up in an arc, bounces once, and stays nailed on the floor!
                                let spawn_count = if step_len > 14.0 { 2 } else { 1 };
                                for k in 0..spawn_count {
                                    let seed = nid.wrapping_mul(2654435761).wrapping_add(k * 97531);
                                    let r0 = ((seed >> 4) & 0xFF) as f32 / 255.0;
                                    let r1 = ((seed >> 12) & 0xFF) as f32 / 255.0;
                                    let r2 = ((seed >> 20) & 0xFF) as f32 / 255.0;
                                    let paw_side = if ((nid + k) & 1) == 0 { 1.0_f32 } else { -1.0_f32 };
                                    let lat_off = paw_side * (5.2 + r0 * 4.0) * self.scale;
                                    let spawn_pt = Vec2::new(
                                        pos.x + smooth_perp.x * lat_off,
                                        pos.y + smooth_perp.y * lat_off,
                                    );
                                    // Spray outward sideways & slightly backward away from the pulling claws
                                    let out_lat = paw_side * (26.0 + r1 * 56.0) * self.scale;
                                    let back_kick = -(18.0 + r2 * 48.0) * self.scale;
                                    let vx = smooth_perp.x * out_lat + dir.x * back_kick;
                                    let vy = smooth_perp.y * out_lat + dir.y * back_kick;
                                    if self.cardboard_crumbs.len() >= 48 {
                                        self.cardboard_crumbs.remove(0);
                                    }
                                    self.cardboard_crumbs.push(CardboardCrumb {
                                        world_pos: spawn_pt,
                                        vel: Vec2::new(vx, vy),
                                        z: 2.0 * self.scale,
                                        vz: (72.0 + r0 * 64.0) * self.scale,
                                        angle: r2 * 6.28,
                                        ang_vel: paw_side * (8.0 + r1 * 10.0),
                                        size: 1.55 + r1 * 1.15,
                                        color_kind: ((seed >> 2) % 3) as u8,
                                        age: 0.0,
                                        duration: 0.72 + r2 * 0.36,
                                    });
                                }
                                if self.scratch_sound_cd <= 0.0 {
                                    self.pending_sound = Some(SoundCue::PawTap);
                                    self.scratch_sound_cd = 0.26;
                                }
                            }
                        }
                    }
                }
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
                    self.pending_sound = Some(SoundCue::Purr);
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
        self.pending_sound = Some(SoundCue::PawTap);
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
        if loud {
            self.pending_sound = Some(SoundCue::Meow);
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
        self.skid_cooldown = (self.skid_cooldown - dt).max(0.0);
        self.skid_brake_timer = (self.skid_brake_timer - dt).max(0.0);
        self.leap_cooldown = (self.leap_cooldown - dt).max(0.0);
        self.scratch_sound_cd = (self.scratch_sound_cd - dt).max(0.0);

        for skid in &mut self.skids {
            skid.age += dt;
        }
        self.skids.retain(|s| s.age < s.duration);

        for node in &mut self.scratch_nodes {
            node.age += dt;
        }
        self.scratch_nodes.retain(|n| n.age < n.duration);

        // Physics simulation for sprayed cardboard paper shreds (parabolic pop -> tiny bounce -> world-locked settle!)
        let grav = 380.0 * self.scale.max(0.5);
        for c in &mut self.cardboard_crumbs {
            c.age += dt;
            if c.z > 0.0 || c.vz > 0.0 {
                c.world_pos = c.world_pos.add(c.vel.scale(dt));
                c.vz -= grav * dt;
                c.z += c.vz * dt;
                c.angle += c.ang_vel * dt;
                if c.z <= 0.0 {
                    c.z = 0.0;
                    if c.vz < -38.0 * self.scale.max(0.5) {
                        c.vz = -c.vz * 0.28;
                        c.vel = c.vel.scale(0.45);
                        c.ang_vel *= 0.40;
                    } else {
                        c.vz = 0.0;
                        c.vel = Vec2::default();
                        c.ang_vel = 0.0;
                    }
                }
            }
        }
        self.cardboard_crumbs.retain(|c| c.age < c.duration);

        if let Some(last) = self.cursor_hist.back() {
            if self.time - last.time > 0.06 {
                self.cursor_vel = self.cursor_vel.scale(0.82);
            }
        }

        // Detect rapid upward vertical cursor acceleration above the cat ->
        // Tier 1 (38..220 px above): snappy height-adaptive direct ballistic LeapPounce!
        // Tier 2 (>220 px above): cute JumpPrep butt-wiggle calibration -> explosive Super LeapPounce!
        let up_accel = (self.prev_cursor_vel_y - self.cursor_vel.y) / dt;
        self.prev_cursor_vel_y = self.cursor_vel.y;
        let can_leap = matches!(
            self.state,
            CatState::Idle | CatState::Walk | CatState::Trot | CatState::Run | CatState::Sit
        ) && !self.dragging_yarn
            && self.leap_cooldown <= 0.0
            && self.sleep_blend < 0.25;
        let dy_above = self.pos.y - self.cursor.y;
        let dy_projected = dy_above + (-self.cursor_vel.y).max(0.0) * 0.10;
        let vertical_dominant = (-self.cursor_vel.y) > self.cursor_vel.x.abs() * 0.78;
        if can_leap
            && vertical_dominant
            && dy_above > 38.0
            && dy_above < 1400.0
            && ((self.cursor_vel.y < -480.0 && up_accel > 1100.0) || self.cursor_vel.y < -700.0)
        {
            self.idle_timer = 0.0;
            self.leap_cooldown = 1.65;
            if dy_above > 210.0 || dy_projected > 320.0 {
                // High target (or explosive high upward flick) -> calibrate first with adorable butt-wiggle JumpPrep!
                self.state = CatState::JumpPrep {
                    timer: 0.0,
                    duration: 0.54,
                };
            } else {
                // Snappy height-adaptive ballistic leap directly to the cursor!
                let reach = 42.0 * self.scale;
                let to_c = self.cursor.sub(self.pos);
                let dist = to_c.len();
                let landing_dist = (dist - reach * 0.48).max(20.0);
                let target_pos = if dist > 1.0 {
                    self.pos.add(to_c.scale(landing_dist / dist))
                } else {
                    self.pos
                };
                let h_norm = ((dy_projected - 60.0) / 205.0).clamp(0.0, 1.0);
                let peak_height = lerp(20.0, 36.0, h_norm);
                let air_dur = lerp(0.34, 0.45, h_norm);
                self.pending_sound = Some(SoundCue::PawTap);
                self.state = CatState::LeapPounce {
                    timer: 0.0,
                    crouch_dur: 0.075,
                    air_dur,
                    land_dur: 0.11,
                    start_pos: self.pos,
                    target_pos,
                    peak_height,
                    super_leap: false,
                };
            }
        }

        let want_yarn = self.dragging_yarn && self.drag_style == DragStyle::YarnBall;
        let want_cardboard = self.dragging_yarn && self.drag_style == DragStyle::Cardboard;
        let target_yarn_alpha = if want_yarn { 1.0 } else { 0.0 };
        self.yarn_alpha = lerp(self.yarn_alpha, target_yarn_alpha, exp_alpha(12.0, dt));
        let target_scratch_blend = if want_cardboard { 1.0 } else { 0.0 };
        self.scratch_drag_blend = lerp(self.scratch_drag_blend, target_scratch_blend, exp_alpha(12.0, dt));
        if want_cardboard {
            // Speed-matched cardboard raking: driven directly by live mouse drag speed so pausing
            // the mouse pauses paw scratching immediately and cleanly!
            let cur_spd = self.cursor_vel.len();
            let body_spd = self.vel.len();
            let mouse_moving = cur_spd > 14.0;
            let effective_spd = if mouse_moving {
                cur_spd.max(body_spd * 0.8)
            } else {
                0.0
            };
            let rake_rate = (effective_spd * 0.048).clamp(0.0, 28.0);
            self.scratch_rake_phase += dt * rake_rate;
            let target_motion = if mouse_moving {
                (effective_spd / 55.0).clamp(0.28, 1.0)
            } else {
                0.0
            };
            self.scratch_motion = lerp(
                self.scratch_motion,
                target_motion,
                exp_alpha(if mouse_moving { 14.0 } else { 22.0 }, dt),
            );
        } else {
            self.scratch_motion = lerp(self.scratch_motion, 0.0, exp_alpha(16.0, dt));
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

                    let near_end = remaining.abs() < 0.34;
                    let target_curl = if near_end {
                        smoothstep(0.0, 0.34, remaining.abs()) * 0.80 + 0.20
                    } else {
                        1.0
                    };
                    *curl = lerp(*curl, target_curl, exp_alpha(11.5, dt));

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
            CatState::JumpPrep { timer, duration } => {
                *timer += dt;
                let dy_now = self.pos.y - self.cursor.y;
                if dy_now < 55.0 {
                    // Cursor dropped back down near cat during wiggle -> cat naturally cancels the jump!
                    self.state = CatState::Idle;
                } else if *timer >= *duration {
                    // Explosive super ballistic leap straight out of the wiggle ALL THE WAY directly to the cursor!
                    let reach = 42.0 * self.scale;
                    let to_c = self.cursor.sub(self.pos);
                    let dist = to_c.len();
                    let landing_dist = (dist - reach * 0.45).max(40.0);
                    let target_pos = if dist > 1.0 {
                        self.pos.add(to_c.scale(landing_dist / dist))
                    } else {
                        self.pos
                    };
                    let span_norm = ((landing_dist - 200.0) / 700.0).clamp(0.0, 1.0);
                    let air_dur = lerp(0.45, 0.68, span_norm);
                    self.pending_sound = Some(SoundCue::PawTap);
                    self.state = CatState::LeapPounce {
                        timer: 0.0,
                        crouch_dur: 0.0,
                        air_dur,
                        land_dur: 0.14,
                        start_pos: self.pos,
                        target_pos,
                        peak_height: 43.0,
                        super_leap: true,
                    };
                }
            }
            CatState::LeapPounce {
                timer,
                crouch_dur,
                air_dur,
                land_dur,
                start_pos,
                target_pos,
                ..
            } => {
                *timer += dt;
                let total = *crouch_dur + *air_dur + *land_dur;
                if *timer >= total {
                    let dir = target_pos.sub(*start_pos).normalized();
                    self.pos = *target_pos;
                    self.vel = dir.scale(48.0);
                    for i in 0..4 {
                        self.foot_world[i] = rest_foot_world(i, self.yaw);
                    }
                    self.foot_step = [None; 4];
                    self.state = CatState::Idle;
                }
            }
            _ => {}
        }

        let reach = if self.dragging_yarn {
            42.0 * self.scale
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
        let mut turned_yaw = false;
        if can_move {
            let lead_pos = self.cursor.add(self.cursor_vel.scale(0.065));
            let to_lead = lead_pos.sub(self.pos);
            let dist = to_lead.len();

            if matches!(self.state, CatState::JumpPrep { .. }) {
                // Planted on the floor aiming up at the high cursor while wiggling!
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(18.0, dt));
                let desired_yaw = to_lead.y.atan2(to_lead.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 16.0, dt);
                turned_yaw = true;
            } else if let CatState::LeapPounce {
                timer,
                crouch_dur,
                air_dur,
                start_pos,
                ref mut target_pos,
                super_leap,
                ..
            } = self.state
            {
                // True ballistic parabolic leap directly from start_pos -> target_pos (cursor)!
                let flight_dir = target_pos.sub(start_pos);
                let desired_yaw = if flight_dir.len() > 2.0 {
                    flight_dir.y.atan2(flight_dir.x)
                } else {
                    to_lead.y.atan2(to_lead.x)
                };
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 16.0, dt);
                turned_yaw = true;

                if timer < crouch_dur {
                    // Brief spring crouch before takeoff
                    self.vel = self.vel.lerp(Vec2::default(), exp_alpha(20.0, dt));
                } else if timer < crouch_dur + air_dur {
                    let air_u = ((timer - crouch_dur) / air_dur).clamp(0.0, 1.0);
                    // Mild early homing while ascending so a still-moving cursor gets tracked all the way to its exact position
                    if air_u < 0.52 {
                        let to_cur_from_start = self.cursor.sub(start_pos);
                        let d_span = to_cur_from_start.len();
                        let desired_land = if d_span > 1.0 {
                            let land_d = (d_span - reach * 0.46).max(20.0);
                            start_pos.add(to_cur_from_start.scale(land_d / d_span))
                        } else {
                            start_pos
                        };
                        let home_rate = if super_leap { 7.0 } else { 5.5 };
                        *target_pos = target_pos.lerp(desired_land, exp_alpha(home_rate, dt));
                    }
                    // Smooth ballistic horizontal travel (fast launch, crisp touchdown at target_pos!)
                    let travel_u = 1.0 - (1.0 - air_u).powf(1.25);
                    let next_pos = start_pos.lerp(*target_pos, travel_u);
                    self.vel = next_pos.sub(self.pos).scale(1.0 / dt);
                    self.pos = next_pos;
                } else {
                    // Touchdown cushion right at target_pos
                    self.pos = *target_pos;
                    self.vel = self.vel.lerp(Vec2::default(), exp_alpha(18.0, dt));
                }
            } else if self.skid_brake_timer > 0.0 {
                // Authentic claw-dug-in braking slide: firm friction slows the cat ~25-35px across the
                // straight cardboard claw tracks so both cat and scratches stay framed cleanly!
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(11.5, dt));
                self.pos = self.pos.add(self.vel.scale(dt));
                let desired_yaw = to_lead.y.atan2(to_lead.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 5.5, dt);
                turned_yaw = true;
            } else if want_cardboard {
                // Hip-Led Cardboard Drag: raised hindquarters lead along `drag_dir`, facing opposite toward the
                // fresh scratch track so the outstretched flat front paws stay planted right at the cursor!
                self.turning_in_place = false;
                let drag_dir = self.scratch_drag_dir;
                let target_pos = self.cursor.add(drag_dir.scale(30.0 * self.scale));
                let desired_vel = target_pos.sub(self.pos).scale(16.0);
                self.vel = self.vel.lerp(desired_vel, exp_alpha(20.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                let desired_yaw = (-drag_dir.y).atan2(-drag_dir.x);
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 14.0, dt);
                turned_yaw = true;
            } else if dist > reach * 0.92 {
                self.turning_in_place = false;
                let dir = to_lead.normalized();

                // Detect hard high-speed direction reversal (> 110 deg, dot < -0.35) -> brake skid + cardboard claw marks!
                let cur_speed = self.vel.len();
                if cur_speed > 230.0 && self.skid_cooldown <= 0.0 && !self.dragging_yarn {
                    let vel_dir = self.vel.scale(1.0 / cur_speed);
                    let dot = vel_dir.x * dir.x + vel_dir.y * dir.y;
                    if dot < -0.35 {
                        if self.skids.len() >= 6 {
                            self.skids.remove(0);
                        }
                        self.skids.push(SkidMark {
                            world_pos: self.pos.add(vel_dir.scale(10.0 * self.scale)),
                            dir: vel_dir,
                            age: 0.0,
                            duration: 0.92,
                        });
                        // Dig claws in immediately: cap sliding momentum so the cat skids ~25-35px cleanly
                        self.vel = vel_dir.scale(cur_speed.min(310.0));
                        self.skid_cooldown = 0.45;
                        self.skid_brake_timer = 0.28;
                        self.body_lean_vel -= 4.8;
                        self.pending_sound = Some(SoundCue::PawTap);
                    }
                }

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

                let desired_yaw = if want_cardboard {
                    // Cardboard mode: cat faces OPPOSITE to drag motion (looking at the cardboard scratches)
                    // while backing up toward the cursor!
                    (-to_lead.y).atan2(-to_lead.x)
                } else {
                    to_lead.y.atan2(to_lead.x)
                };
                damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 16.0, dt);
                turned_yaw = true;
            } else if dist < reach * 0.48 && self.cursor_vel.len() > 75.0 && !self.dragging_yarn {
                self.turning_in_place = false;
                let away = self.pos.sub(self.cursor).normalized();
                let backup_vel = away.scale(125.0);
                self.vel = self.vel.lerp(backup_vel, exp_alpha(14.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));
            } else {
                self.vel = self.vel.lerp(Vec2::default(), exp_alpha(14.0, dt));
                self.pos = self.pos.add(self.vel.scale(dt));

                // ±40° (0.68 rad) HEAD-ONLY DEADZONE:
                // Slight cursor movement within ±40° only turns the cat's head, eyes & ears!
                // Only when the cursor orbits past ~40° does the body gracefully turn with world-space foot pinning!
                if dist_to_cursor > 8.0 {
                    let desired_yaw = to_cursor.y.atan2(to_cursor.x);
                    let angle_err = wrap_angle(desired_yaw - self.yaw).abs();
                    if want_cardboard {
                        // Hold backwards-facing orientation steadily when pausing mid-scratch!
                        self.turning_in_place = false;
                    } else if self.dragging_yarn || matches!(self.state, CatState::PawSwat { .. }) {
                        self.turning_in_place = false;
                        damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 15.0, dt);
                        turned_yaw = true;
                    } else if matches!(self.state, CatState::Idle) {
                        if angle_err > 0.68 {
                            self.turning_in_place = true;
                        } else if angle_err < 0.14 {
                            self.turning_in_place = false;
                        }
                        if self.turning_in_place {
                            damp_angle(&mut self.yaw, &mut self.yaw_vel, desired_yaw, 6.2, dt);
                            turned_yaw = true;
                        }
                    } else if self.idle_timer > 0.45 && matches!(self.state, CatState::Loading) {
                        let sin_y = self.yaw.sin();
                        if sin_y < 0.45 {
                            let preferred = if self.yaw.cos() >= 0.0 { 0.72 } else { PI - 0.72 };
                            damp_angle(&mut self.yaw, &mut self.yaw_vel, preferred, 4.2, dt);
                            turned_yaw = true;
                        }
                    }
                } else {
                    self.turning_in_place = false;
                    if self.idle_timer > 0.45 && matches!(self.state, CatState::Loading) {
                        let sin_y = self.yaw.sin();
                        if sin_y < 0.45 {
                            let preferred = if self.yaw.cos() >= 0.0 { 0.72 } else { PI - 0.72 };
                            damp_angle(&mut self.yaw, &mut self.yaw_vel, preferred, 4.2, dt);
                            turned_yaw = true;
                        }
                    }
                }
            }
        } else {
            self.turning_in_place = false;
            self.vel = self.vel.lerp(Vec2::default(), exp_alpha(10.0, dt));
            self.pos = self.pos.add(self.vel.scale(dt));
        }

        if !turned_yaw {
            self.yaw_vel *= (-14.0 * dt).exp();
            if self.yaw_vel.abs() < 0.02 {
                self.yaw_vel = 0.0;
            }
        }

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
                let any_stepping = self.foot_step.iter().any(|s| s.is_some());
                if !self.turning_in_place && !any_stepping {
                    self.idle_timer += dt;
                } else {
                    self.idle_timer = 0.0;
                }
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

        // Advance gait phase for Walk, Trot, Run (in REVERSE when backing up during Cardboard drag!), and Purr/Dizzy
        let gait_dir = if want_cardboard { -1.0_f32 } else { 1.0_f32 };
        let mut purr_walk = 0.0_f32;
        let mut dizzy_run = 0.0_f32;
        match self.state {
            CatState::Walk => {
                self.gait_phase =
                    (self.gait_phase + gait_dir * dt * (speed / 52.0).clamp(1.2, 3.0)).rem_euclid(1.0);
            }
            CatState::Trot => {
                self.gait_phase =
                    (self.gait_phase + gait_dir * dt * (speed / 72.0).clamp(2.3, 4.4)).rem_euclid(1.0);
            }
            CatState::Run => {
                self.gait_phase =
                    (self.gait_phase + gait_dir * dt * (speed / 108.0).clamp(3.2, 5.4)).rem_euclid(1.0);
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
        let target_drowsy = if matches!(self.state, CatState::Sleep) {
            1.0
        } else if let Some(wu) = wake_u {
            let groggy = (1.0 - smoothstep(0.0, 0.24, wu)) * 0.65;
            let pre_squint =
                smoothstep(0.32, 0.45, wu) * (1.0 - smoothstep(0.72, 0.84, wu)) * 0.45;
            groggy.max(pre_squint)
        } else if matches!(self.state, CatState::LieDown) {
            smoothstep(0.32, 0.90, lie_u)
        } else if matches!(self.state, CatState::Sit)
            && self.idle_timer > 2.02
            && self.idle_timer < 2.40
        {
            (((self.idle_timer - 2.02) / 0.38) * PI).sin() * 0.65
        } else {
            0.0
        };
        let target_loading = if matches!(self.state, CatState::Loading) {
            1.0
        } else {
            0.0
        };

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

        // WORLD-SPACE FOOT PINNING UPDATE (eliminates rotating-podium sliding completely!):
        // While standing/turning in Idle, grounded feet stay locked to world XZ floor coordinates;
        // each individual paw only lifts and takes a crisp arc step once body rotation stretches it past 6.5 units!
        let pin_eligible = matches!(self.state, CatState::Idle)
            && self.walk_blend < 0.16
            && self.trot_blend < 0.16
            && self.run_blend < 0.16
            && self.sit_blend < 0.10
            && self.lie_blend < 0.10
            && self.sleep_blend < 0.10
            && self.yarn_alpha < 0.05;

        if pin_eligible {
            self.foot_pin_blend = lerp(self.foot_pin_blend, 1.0, exp_alpha(16.0, dt));
            for i in 0..4 {
                if let Some(mut st) = self.foot_step[i] {
                    st.timer += dt;
                    if st.timer >= st.duration {
                        self.foot_world[i] = (st.target_x, st.target_z);
                        self.foot_step[i] = None;
                    } else {
                        let u = smoothstep(0.0, 1.0, (st.timer / st.duration).clamp(0.0, 1.0));
                        self.foot_world[i] = (
                            lerp(st.start_x, st.target_x, u),
                            lerp(st.start_z, st.target_z, u),
                        );
                        self.foot_step[i] = Some(st);
                    }
                }
            }

            let in_air = self.foot_step.iter().filter(|s| s.is_some()).count();
            let mut best_idx = None;
            let mut best_err = 0.0_f32;
            for i in 0..4 {
                if self.foot_step[i].is_some() {
                    continue;
                }
                let ideal = rest_foot_world(i, self.yaw);
                let err = (self.foot_world[i].0 - ideal.0).hypot(self.foot_world[i].1 - ideal.1);
                // Slightly prioritize front paws so the cat leads turns naturally with its front feet!
                let weighted = err + if i < 2 { 0.8 } else { 0.0 };
                if weighted > best_err {
                    best_err = weighted;
                    best_idx = Some((i, err));
                }
            }

            if let Some((idx, err)) = best_idx {
                let adj_busy = match idx {
                    0 => self.foot_step[1].is_some() || self.foot_step[2].is_some(),
                    1 => self.foot_step[0].is_some() || self.foot_step[3].is_some(),
                    2 => self.foot_step[3].is_some() || self.foot_step[0].is_some(),
                    _ => self.foot_step[2].is_some() || self.foot_step[1].is_some(),
                };
                let should_step = (in_air == 0 && err > 6.4)
                    || (in_air == 1 && !adj_busy && err > 8.6);
                if should_step {
                    // Anticipate a touch of upcoming yaw so the planted foot lands cleanly ahead of the turn
                    let lead_yaw = wrap_angle(self.yaw + (self.yaw_vel * 0.08).clamp(-0.22, 0.22));
                    let target = rest_foot_world(idx, lead_yaw);
                    self.foot_step[idx] = Some(FootStep {
                        start_x: self.foot_world[idx].0,
                        start_z: self.foot_world[idx].1,
                        target_x: target.0,
                        target_z: target.1,
                        timer: 0.0,
                        duration: 0.16,
                    });
                }
            }
        } else {
            self.foot_pin_blend = lerp(self.foot_pin_blend, 0.0, exp_alpha(18.0, dt));
            self.foot_step = [None; 4];
            for i in 0..4 {
                self.foot_world[i] = rest_foot_world(i, self.yaw);
            }
        }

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
        let lazy_lift_wander = 0.60
            + 0.24 * (self.tail_phase * 0.37).sin()
            + 0.14 * (self.tail_tip_phase * 0.23 + 1.3).cos();
        let desired_tail_lift = if matches!(self.state, CatState::Purr { .. } | CatState::Meow { .. })
            || self.dragging_yarn
        {
            0.94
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
        let target_turn_bend = (self.yaw_vel * 1.15).clamp(-6.5, 6.5);
        self.turn_bend = lerp(self.turn_bend, target_turn_bend, exp_alpha(11.0, dt));

        let target_head_rel = if want_cardboard {
            // Focus straight ahead on the cardboard scratches being raked!
            0.0
        } else if matches!(self.state, CatState::Meow { .. }) {
            let viewer_angle = PI * 0.5;
            wrap_angle(viewer_angle - self.yaw).clamp(-0.75, 0.75)
        } else if matches!(self.state, CatState::Sleep | CatState::LieDown) {
            0.34 * self.sleep_blend
        } else if dist_to_cursor > 6.0
            && !matches!(self.state, CatState::Purr { .. } | CatState::Dizzy { .. })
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

        // Natural downward gaze toward the cursor resting on the desk floor (negative pitch = nod down!).
        // Close cursor -> curious ~11-16 deg downward look; distant sprint -> look ahead; Meow -> look up at user!
        let cursor_world_dist = (dist_to_cursor / (self.scale * 1.15)).max(16.0);
        let cursor_look_down = -(15.5 / (cursor_world_dist + 24.0)).atan().clamp(0.09, 0.27);
        let target_head_pitch = if want_cardboard {
            -0.25
        } else {
            match self.state {
                CatState::Meow { timer, duration, .. } => {
                    let u = (timer / duration).clamp(0.0, 1.0);
                    (u * PI).sin() * 0.24
                }
                CatState::WakeStretch { timer, duration } => {
                    let u = (timer / duration).clamp(0.0, 1.0);
                    smoothstep(0.24, 0.50, u) * (1.0 - smoothstep(0.72, 0.94, u)) * 0.20
                }
                CatState::PawSwat { .. } => -0.25,
                CatState::JumpPrep { .. } => 0.26,
                CatState::LeapPounce {
                    timer,
                    crouch_dur,
                    air_dur,
                    ..
                } => {
                    if timer < crouch_dur {
                        0.22
                    } else {
                        let air_u = ((timer - crouch_dur) / air_dur.max(0.01)).clamp(0.0, 1.0);
                        lerp(0.30, -0.20, smoothstep(0.35, 0.90, air_u))
                    }
                }
                CatState::Run => cursor_look_down * 0.55,
                CatState::Trot => cursor_look_down * 0.78,
                CatState::Loading => -0.14,
                CatState::Sit => cursor_look_down.min(-0.15),
                CatState::LieDown | CatState::Sleep => -0.14 * self.sleep_blend - 0.12 * (1.0 - self.sleep_blend),
                CatState::Purr { .. } | CatState::Dizzy { .. } => -0.06,
                _ => cursor_look_down,
            }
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
}
