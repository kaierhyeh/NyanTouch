use std::f32::consts::PI;

use crate::math::{lerp, smoothstep, solve_two_bone_ik, wrap_angle, Vec2, Vec3};

use super::controller::CatController;
use super::{CatRigPose, CatState, CrumbRender, EyeMode, LegPose, PawSide, ScratchSeg};

impl CatController {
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
        let mut stretch_paw = 0.0_f32;
        let mut stretch_chest = 0.0_f32;
        let mut stretch_pelvis = 0.0_f32;
        let mut stretch_tail = 0.0_f32;
        let mut stretch_peak = 0.0_f32;
        let mut chest_rear_up = 0.0;
        let mut body_pitch_extra = 0.0;
        let mut flop_kick = 0.0_f32;
        let mut leap_air = 0.0_f32;
        let mut leap_air_u = 0.0_f32;
        let mut leap_crouch = 0.0_f32;
        let mut leap_land = 0.0_f32;
        let mut leap_prep = 0.0_f32;
        let mut leap_prep_timer = 0.0_f32;
        let mut leap_wiggle = 0.0_f32;
        let mut leap_prep_tread = 0.0_f32;
        let mut leap_paw_bat = 0.0_f32;
        let mut fx_leap_puff = 0.0_f32;
        let skid_brake = smoothstep(0.0, 0.22, self.skid_brake_timer);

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

        let cursor_dist_px = self.cursor.sub(self.pos).len();
        let strike_reach_x = (cursor_dist_px / (self.scale * 1.15)).clamp(24.0, 38.0);

        let mut swat_whip_l = 0.0_f32;
        let mut swat_whip_r = 0.0_f32;

        match self.state {
            CatState::PawSwat {
                side,
                timer,
                duration,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let windup = if u < 0.28 {
                    smoothstep(0.0, 0.28, u)
                } else if u < 0.45 {
                    1.0 - smoothstep(0.28, 0.45, u)
                } else {
                    0.0
                };
                let whip = if u > 0.30 && u < 0.50 {
                    ((u - 0.30) / 0.20 * PI).sin()
                } else {
                    0.0
                };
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
                let u = (timer / duration).clamp(0.0, 1.0);
                let theta = smoothstep(0.0, 1.0, u) * 2.0 * PI;
                let r_env = (u * PI).sin().powf(0.5);
                let radius = 15.0 * r_env;
                let ang = base_yaw + theta;
                let center_x = -base_yaw.sin() * radius;
                let center_z = base_yaw.cos() * radius;
                orbit_offset = Vec3::new(
                    center_x + ang.sin() * radius,
                    0.0,
                    center_z - ang.cos() * radius,
                );
                total_yaw = ang;
                spine_turn_curve = r_env * 4.8;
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
                let u = (timer / duration).clamp(0.0, 1.0);
                if u < 0.42 {
                    let chase_u = u / 0.42;
                    let theta = chase_u * chase_u * 4.5 * PI;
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
                    spine_turn_curve = r_env * 6.5;
                } else if u < 0.85 {
                    let end_theta = 4.5 * PI;
                    let fall_u = smoothstep(0.42, 0.56, u);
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
                stretch_paw = smoothstep(0.18, 0.44, u) * (1.0 - smoothstep(0.76, 0.96, u));
                stretch_chest = smoothstep(0.24, 0.50, u) * (1.0 - smoothstep(0.72, 0.94, u));
                stretch_pelvis = smoothstep(0.28, 0.54, u) * (1.0 - smoothstep(0.68, 0.90, u));
                stretch_tail = smoothstep(0.32, 0.58, u) * (1.0 - smoothstep(0.70, 0.95, u));
                stretch_peak = smoothstep(0.44, 0.54, u) * (1.0 - smoothstep(0.68, 0.78, u));
                if stretch_peak > 0.52 {
                    eye_mode = EyeMode::Happy;
                } else if u > 0.88 && u < 0.95 {
                    eye_mode = EyeMode::Blink;
                }
                fx_zzz = 0.0;
            }
            CatState::Loading => {
                fx_zzz = 0.0;
            }
            CatState::JumpPrep { timer, duration } => {
                // Iconic feline high-jump calibration: chest crouched low, rear slightly raised,
                // adorable side-to-side butt wiggle + alternating hind-foot calibration treads!
                let u = (timer / duration).clamp(0.0, 1.0);
                leap_prep = smoothstep(0.0, 0.18, u);
                leap_prep_timer = timer;
                let wiggle_env = smoothstep(0.10, 0.28, u) * (1.0 - smoothstep(0.86, 1.0, u) * 0.25);
                leap_wiggle = (timer * 25.0).sin() * wiggle_env * 5.2;
                leap_prep_tread = (timer * 25.0).sin() * wiggle_env;
                body_pitch_extra = -0.22 * leap_prep;
                fx_zzz = 0.0;
            }
            CatState::LeapPounce {
                timer,
                crouch_dur,
                air_dur,
                land_dur,
                peak_height,
                ..
            } => {
                if timer < crouch_dur && crouch_dur > 0.001 {
                    let cu = (timer / crouch_dur).clamp(0.0, 1.0);
                    leap_crouch = (cu * PI).sin();
                    body_pitch_extra = -leap_crouch * 0.22;
                } else if timer < crouch_dur + air_dur {
                    let air_u = ((timer - crouch_dur) / air_dur).clamp(0.0, 1.0);
                    leap_air_u = air_u;
                    // Crisp ballistic gravity parabola: fast launch, natural apex, snappy descent!
                    let arc = 4.0 * air_u * (1.0 - air_u);
                    leap_air = arc.powf(0.82);
                    let max_jump = (peak_height / (self.scale / 1.28).max(1.0)).clamp(18.0, 44.0);
                    jump_y = arc * max_jump;

                    // Takeoff burst puff & upward launch speed-lines right at launch!
                    if air_u < 0.36 {
                        fx_leap_puff = ((air_u / 0.36) * PI).sin();
                    }

                    // Natural ballistic pitch: upward launch (+0.48) -> level apex (0.0) -> forward-downward pounce dive (-0.30)!
                    let pitch_arc = lerp(0.48, -0.32, smoothstep(0.10, 0.90, air_u));
                    chest_rear_up = (1.0 - air_u * 1.45).max(-0.35) * 9.5 * leap_air;
                    body_pitch_extra = pitch_arc * (0.35 + 0.65 * leap_air);
                    leap_paw_bat = (air_u * 2.5 * PI).sin() * leap_air * (1.0 - smoothstep(0.65, 1.0, air_u));
                    mouth_open = (leap_air * 0.42).clamp(0.0, 0.42);
                } else {
                    // Front-paws-first cushioned touchdown squash & brisk recovery!
                    let lu = ((timer - crouch_dur - air_dur) / land_dur.max(0.01)).clamp(0.0, 1.0);
                    leap_land = (lu * PI).sin();
                    body_pitch_extra = -leap_land * 0.16;
                }
                fx_zzz = 0.0;
            }
            _ => {}
        }

        let yarn_push = if matches!(self.state, CatState::PawSwat { .. } | CatState::Roll { .. }) {
            0.0
        } else {
            self.yarn_alpha
        };
        let scratch_drag = if matches!(self.state, CatState::PawSwat { .. } | CatState::Roll { .. }) {
            0.0
        } else {
            self.scratch_drag_blend
        };

        let pin_step_bob = self
            .foot_step
            .iter()
            .filter_map(|s| s.as_ref())
            .map(|st| (st.timer / st.duration * PI).sin())
            .fold(0.0_f32, f32::max)
            * 0.9
            * self.foot_pin_blend;
        let walk_bob =
            self.walk_blend * 1.6 * (self.gait_phase * 4.0 * PI).sin().abs() + pin_step_bob;
        let trot_bob = self.trot_blend * (self.gait_phase * 2.0 * PI).sin().abs() * 2.7;
        let run_extend = 0.5 - 0.5 * (self.gait_phase * 2.0 * PI).cos();
        let run_hop =
            self.run_blend * (1.8 + (self.gait_phase * 4.0 * PI - 0.6).sin().max(0.0) * 3.8);
        let run_pitch_wave = self.run_blend * (self.gait_phase * 2.0 * PI - 0.9).sin() * 0.16;
        let body_stretch = lerp(
            1.0 + self.trot_blend * 0.10 + self.walk_blend * 0.03,
            lerp(0.70, 1.34, run_extend),
            self.run_blend,
        ) * (1.0 - leap_crouch * 0.18 - leap_prep * 0.14 - leap_land * 0.14 + leap_air * 0.26)
            * (1.0 - skid_brake * 0.10);
        let sit = self.sit_blend;
        let lie = self.lie_blend;
        let sleep = self.sleep_blend;
        let rest_floor = (sit + lie + sleep).clamp(0.0, 1.0);
        let stretch_pulse = (t * 9.5).sin() * 0.45 * stretch_peak;

        // Dedicated Maine Coon skeletal proportion overrides:
        // +16% elongated large-breed torso, +18% taller legs, larger ears, and lower head-to-body ratio!
        let is_mc = self.coat.is_maine_coon();
        let mc_torso = if is_mc { 1.16 } else { 1.0 };
        let mc_leg = if is_mc { 1.18 } else { 1.0 };
        let mc_upright = (1.0 - lie).max(0.0) * (1.0 - sleep).max(0.0) * (1.0 - roll_blend);
        let mc_pelvis_lift = if is_mc { lerp(3.4, 1.2, sit) * mc_upright } else { 0.0 };
        let mc_chest_lift = if is_mc { lerp(3.5, 2.8, sit) * mc_upright } else { 0.0 };

        let pelvis_y = lerp(20.2, 11.4, sit);
        let pelvis_y = lerp(pelvis_y, 9.6, lie);
        let pelvis_y = lerp(pelvis_y, 9.2, sleep);
        let pelvis_y = lerp(pelvis_y, 18.8, yarn_push);
        let pelvis_y = lerp(pelvis_y, 24.8, scratch_drag);
        let pelvis_y = lerp(pelvis_y, 27.6 + stretch_pulse * 0.8, stretch_pelvis);
        let pelvis_y = lerp(pelvis_y, lerp(16.8, 15.2, run_extend), self.run_blend);
        let pelvis_y = (lerp(pelvis_y, 13.0, roll_blend)
            + mc_pelvis_lift
            - swat_pelvis_drop
            - leap_crouch * 6.5
            - leap_land * 5.2
            + leap_prep * 2.2
            - skid_brake * 5.2)
            .max(8.2)
            + walk_bob * 0.55
            + trot_bob * 0.75
            + run_hop
            + jump_y;

        let chest_y = lerp(18.6, 22.4, sit);
        let chest_y = lerp(chest_y, 10.6, lie);
        let chest_y = lerp(chest_y, 9.6, sleep);
        let chest_y = lerp(chest_y, 13.4, yarn_push);
        let chest_y = lerp(chest_y, 10.6, scratch_drag);
        let chest_y = lerp(chest_y, 10.2 - stretch_pulse * 0.5, stretch_chest);
        let chest_y = lerp(chest_y, lerp(15.6, 17.4, run_extend), self.run_blend);
        let chest_y = (lerp(chest_y, 15.0, roll_blend)
            + mc_chest_lift
            + chest_rear_up
            - leap_crouch * 6.2
            - leap_prep * 7.8
            - leap_land * 6.0
            + skid_brake * 2.4)
            .max(9.0)
            + breath * (0.45 + sleep * 0.55)
            + walk_bob
            + trot_bob
            + run_hop
            + jump_y;

        let catwalk_sway = (self.gait_phase * 2.0 * PI).sin()
            * (self.walk_blend * 1.8 + self.trot_blend * 2.4)
            * (1.0 - roll_blend);
        let track_lean_z =
            self.head_yaw_rel.sin() * 4.2 * (1.0 - lie) * (1.0 - sleep) * (1.0 - roll_blend);

        let half_len = 13.2
            * mc_torso
            * body_stretch
            * (1.0 + 0.24 * stretch_chest + 0.14 * scratch_drag + stretch_pulse * 0.015)
            * lerp(1.0, 0.56, sit)
            * lerp(1.0, 0.86, lie * (1.0 - sleep))
            * lerp(1.0, 0.70, sleep)
            * lerp(1.0, 0.50, roll_blend);
        let curl_z = sleep * 6.8;
        let hip_lead_sway =
            (self.gait_phase * 2.0 * PI).sin() * 2.2 * scratch_drag * self.scratch_motion;

        let p0 = Vec3::new(
            -half_len + swat_lunge_x * 0.35,
            pelvis_y,
            -curl_z * 0.42 + spine_turn_curve * 0.45 - catwalk_sway * 0.6 + leap_wiggle + hip_lead_sway,
        );
        let p4 = Vec3::new(
            half_len + swat_lunge_x,
            chest_y,
            curl_z * 0.34 + spine_turn_curve * 0.55 + catwalk_sway * 0.5 + track_lean_z * 0.55,
        );
        let run_arch = self.run_blend * (1.0 - run_extend) * 3.2;
        let mid_y = (pelvis_y + chest_y) * 0.5
            - lerp(0.5, -2.5, sit)
            - stretch_chest * 3.2
            - scratch_drag * 1.8
            + lie * 0.6
            + sleep * 0.8
            + run_arch
            + roll_blend * 9.5;
        let p2 = Vec3::new(
            -roll_blend * 2.5,
            mid_y,
            -curl_z * 0.22 - spine_turn_curve * 0.25 + catwalk_sway * 0.2,
        );
        let p1 = p0
            .lerp(p2, 0.5)
            .add(Vec3::new(-roll_blend * 2.8, roll_blend * 3.8, 0.0));
        let p3 = p2
            .lerp(p4, 0.5)
            .add(Vec3::new(roll_blend * 2.2, roll_blend * 3.5, 0.0));

        let spine_local = [p0, p1, p2, p3, p4];
        let loaf_plump = lie * 0.55 + sleep * 0.75;
        let spine_radii = [
            lerp(10.0 + loaf_plump * 0.6, 9.6, roll_blend),
            lerp(9.7 + loaf_plump * 0.8, 10.4, roll_blend),
            lerp(9.5 + loaf_plump * 0.9, 10.6, roll_blend),
            lerp(10.1 + loaf_plump * 0.7, 10.4, roll_blend),
            lerp(9.9 + loaf_plump * 0.4, 9.6, roll_blend),
        ];

        let head_x_off = lerp(lerp(5.8, 2.8, sit), 4.6, lie);
        let head_x_off = lerp(head_x_off, 3.4, sleep)
            + 3.4 * stretch_chest
            + 2.4 * scratch_drag
            + 2.2 * yarn_push;
        let head_y_off = lerp(lerp(11.6, 12.6, sit), 9.2, lie);
        let head_y_off = lerp(head_y_off, 4.8, sleep) - 1.8 * scratch_drag + if is_mc { 0.85 * mc_upright } else { 0.0 };
        let head_y_off = lerp(head_y_off, 9.4, yarn_push);
        let head_y_off = lerp(head_y_off, 7.2, stretch_chest);
        let head_stand = Vec3::new(
            half_len + swat_lunge_x + head_x_off,
            chest_y + head_y_off + breath * 0.3,
            curl_z * 0.72 + spine_turn_curve * 0.9 + track_lean_z,
        );
        let head_roll_pos = Vec3::new(6.8, 12.2 + jump_y, 0.0);
        let head_local = head_stand.lerp(head_roll_pos, roll_blend);

        let head_rx = lerp(if is_mc { 14.9 } else { 15.8 }, 13.6, roll_blend);
        let head_ry = lerp(if is_mc { 13.2 } else { 14.0 }, 13.0, roll_blend);

        let mc_ear_h = if is_mc { 6.8 } else { 0.0 };
        let mc_ear_w = if is_mc { 1.45 } else { 0.0 };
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
                Vec3::new(
                    0.4 + ear_sweep * 2.0,
                    15.2 + mc_ear_h * 0.25 - sleep * 0.5,
                    s * (8.9 + mc_ear_w * 0.7),
                ),
                Vec3::new(
                    -0.2 + ear_sweep * 4.0,
                    20.4 + mc_ear_h * 0.60 - sleep * 0.9,
                    s * (9.2 + mc_ear_w * 1.1 + ear_twitch * 2.5),
                ),
                Vec3::new(
                    -0.8 + ear_sweep * 5.8,
                    24.2 + mc_ear_h - sleep * 1.2,
                    s * (8.9 + mc_ear_w * 1.6 + ear_twitch * 3.8),
                ),
            ];
            let roll_pts = [
                Vec3::new(-1.0, 8.0, s * 5.2),
                Vec3::new(-4.8, 11.8, s * 5.8),
                Vec3::new(-8.6, 13.4, s * 5.6),
                Vec3::new(-11.8, 13.6, s * 5.0),
            ];
            let yaw_rel = self.head_yaw_rel * (1.0 - roll_blend);
            let tilt = self.head_tilt_roll * (1.0 - roll_blend);
            let ear_nod = self.head_pitch * 0.40 * (1.0 - roll_blend);
            [
                head_local.add(
                    stand_pts[0]
                        .lerp(roll_pts[0], roll_blend)
                        .rotate_z(ear_nod)
                        .rotate_x(tilt)
                        .rotate_y(yaw_rel),
                ),
                head_local.add(
                    stand_pts[1]
                        .lerp(roll_pts[1], roll_blend)
                        .rotate_z(ear_nod)
                        .rotate_x(tilt)
                        .rotate_y(yaw_rel),
                ),
                head_local.add(
                    stand_pts[2]
                        .lerp(roll_pts[2], roll_blend)
                        .rotate_z(ear_nod)
                        .rotate_x(tilt)
                        .rotate_y(yaw_rel),
                ),
                head_local.add(
                    stand_pts[3]
                        .lerp(roll_pts[3], roll_blend)
                        .rotate_z(ear_nod)
                        .rotate_x(tilt)
                        .rotate_y(yaw_rel),
                ),
            ]
        };
        let ear_l_local = make_ear(-1.0);
        let ear_r_local = make_ear(1.0);

        let walk_offsets = [0.75_f32, 0.25, 0.00, 0.50];
        let trot_offsets = [0.00_f32, 0.50, 0.50, 0.00];
        let run_offsets = [0.00_f32, 0.08, 0.46, 0.54];
        let (sin_inv, cos_inv) = (-total_yaw).sin_cos();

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
                let u = r_ph / r_swing;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                let u = (r_ph - r_swing) / (1.0 - r_swing);
                (lerp(1.0, -1.0, u), 0.0)
            };

            let stride_scale_w = if is_front { 8.2 } else { 8.4 };
            let stride_scale_t = if is_front { 11.2 } else { 11.2 };
            let stride_scale_r = if is_front { 16.5 } else { 15.0 };
            let lift_scale_w = if is_front { 4.8 } else { 5.2 };
            let lift_scale_t = if is_front { 6.2 } else { 6.4 };
            let lift_scale_r = if is_front { 6.8 } else { 6.2 };

            let walk_dx = w_stride * stride_scale_w * self.walk_blend;
            let walk_dy = w_lift * lift_scale_w * self.walk_blend;
            let trot_dx = t_stride * stride_scale_t * self.trot_blend;
            let trot_dy = t_lift * lift_scale_t * self.trot_blend;
            let run_dx =
                (r_stride * stride_scale_r + if is_front { 2.0 } else { -1.5 }) * self.run_blend;
            let run_dy = r_lift * lift_scale_r * self.run_blend;
            let brake_brace = if is_front {
                (-self.body_lean).max(0.0) * 5.2 + skid_brake * 10.5 + leap_land * 5.2
            } else {
                -skid_brake * 3.5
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
                let base_z = side * lerp(6.2, 4.8, sit) + spine_turn_curve * 0.4;
                Vec3::new(base_x, base_y, base_z)
            } else {
                let base_x = -half_len + lerp(1.2, 4.5, sit) + walk_dx + trot_dx + run_dx;
                let base_y = 3.5 + walk_dy + trot_dy + run_dy + run_hop * 0.45 + jump_y * 0.6;
                let base_z = side * lerp(6.3, 7.6, sit) + spine_turn_curve * 0.35;
                Vec3::new(base_x, base_y, base_z)
            };

            // World-space pinned foot override during Idle standing / turning (0% floor sliding!)
            if self.foot_pin_blend > 0.01 {
                let (wx, wz) = self.foot_world[i];
                let lx = wx * cos_inv - wz * sin_inv;
                let lz = wx * sin_inv + wz * cos_inv;
                let lift_y = self.foot_step[i]
                    .map(|st| (st.timer / st.duration * PI).sin() * 5.2)
                    .unwrap_or(0.0);
                let pinned = Vec3::new(lx * mc_torso, 3.5 + lift_y, lz);
                paw = paw.lerp(pinned, self.foot_pin_blend);
            }

            if yarn_push > 0.01 && is_front {
                let push_pat = (self.yarn_angle * 1.45 + side * 1.35).sin();
                let push_pos = Vec3::new(
                    half_len + 12.4 + push_pat * 1.6,
                    9.4 + push_pat * 1.9,
                    side * 4.4,
                );
                paw = paw.lerp(push_pos, yarn_push);
            }

            if scratch_drag > 0.01 && is_front {
                // Hip-led cardboard scratching: front feet lay FLAT & STILL dug into the cardboard floor
                // (zero up-and-down lifting!), while the raised hindquarters step backward to pull the claws!
                let scratch_pos = Vec3::new(half_len + 13.8, 3.1, side * 6.0);
                paw = paw.lerp(scratch_pos, scratch_drag);
            }

            if leap_prep > 0.01 {
                if is_front {
                    // Front paws planted forward & flat while chest crouches low
                    let prep_front = Vec3::new(half_len + 6.5, 3.5, side * 6.4);
                    paw = paw.lerp(prep_front, leap_prep);
                } else {
                    // Cute alternating tiny hind-paw calibration tread synced with butt wiggle!
                    let tread_lift = (leap_prep_tread * side).max(0.0) * 3.2;
                    let prep_back = Vec3::new(-half_len - 1.2, 3.5 + tread_lift, side * 7.0);
                    paw = paw.lerp(prep_back, leap_prep);
                }
            }

            if leap_air > 0.01 {
                // Smooth transition from Launch/Ascent (paws wide & high \o/) into Forward-Downward Landing Dive!
                let dive = smoothstep(0.45, 0.95, leap_air_u);
                if is_front {
                    let bat = leap_paw_bat * side;
                    let launch_pos = Vec3::new(
                        half_len + 14.5 + bat * 2.0,
                        chest_y + 11.5 + leap_air * 4.5 + bat * 3.2,
                        side * (16.5 + leap_air * 2.0),
                    );
                    // Landing dive: front paws extend FORWARD & DOWNWARD to touch down first at the cursor!
                    let touchdown_pos = Vec3::new(
                        half_len + 13.0,
                        (chest_y - 13.5).max(3.5),
                        side * 7.2,
                    );
                    let reach_pos = launch_pos.lerp(touchdown_pos, dive);
                    paw = paw.lerp(reach_pos, leap_air);
                } else {
                    // Hind legs push straight back on takeoff, then tuck cleanly forward for landing!
                    let trail_pos = Vec3::new(
                        -half_len - 13.0,
                        (pelvis_y - 15.5).max(5.5),
                        side * 7.4,
                    );
                    let tuck_pos = Vec3::new(
                        -half_len + 1.5,
                        (pelvis_y - 14.0).max(3.8),
                        side * 6.4,
                    );
                    paw = paw.lerp(trail_pos.lerp(tuck_pos, dive), leap_air);
                }
            }

            if stretch_paw > 0.01 || stretch_pelvis > 0.01 {
                if is_front {
                    let stretch_pos = Vec3::new(half_len + 14.5, 3.3, side * 4.0);
                    paw = paw.lerp(stretch_pos, stretch_paw);
                } else {
                    let stretch_pos = Vec3::new(-half_len - 1.5, 3.5, side * 5.8);
                    paw = paw.lerp(stretch_pos, stretch_pelvis);
                }
            }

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
                let base_l = 8.5 * mc_leg;
                let mut l1 = base_l;
                let mut l2 = base_l;
                let mut bend_dir = Vec3::new(-1.0, 0.2, side * 0.1);
                if stretch_paw > 0.01 {
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_stretch = (reach_dist * 0.515).max(base_l);
                    l1 = lerp(l1, tight_stretch, stretch_paw);
                    l2 = lerp(l2, tight_stretch, stretch_paw);
                    bend_dir = bend_dir.lerp(Vec3::new(0.0, -1.0, side * 0.08), stretch_paw);
                }
                if leap_air > 0.01 {
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_leap = (reach_dist * 0.515).max(base_l);
                    l1 = lerp(l1, tight_leap, leap_air);
                    l2 = lerp(l2, tight_leap, leap_air);
                    bend_dir = bend_dir.lerp(Vec3::new(-0.2, -0.95, side * 0.2), leap_air);
                }
                if yarn_push > 0.01 {
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_push = (reach_dist * 0.52).max(base_l);
                    l1 = lerp(l1, tight_push, yarn_push);
                    l2 = lerp(l2, tight_push, yarn_push);
                    bend_dir = bend_dir.lerp(Vec3::new(-0.2, -0.95, side * 0.15), yarn_push);
                }
                let (windup, strike) = if side < 0.0 { paw_swat_l } else { paw_swat_r };
                let whip = if side < 0.0 { swat_whip_l } else { swat_whip_r };
                let mut paw_tip_dir = Vec3::new(0.95, -0.22, 0.0);
                if windup > 0.001 || strike > 0.001 || whip > 0.001 {
                    let w_clamped = windup.clamp(0.0, 1.0);
                    let s_clamped = strike.clamp(0.0, 1.0);
                    let windup_pos = Vec3::new(
                        half_len + 2.5,
                        chest_y + 11.5 + windup * 2.0,
                        side * 27.5,
                    );
                    let strike_pos = Vec3::new(strike_reach_x, 3.3, side * 1.4);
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
                    let reach_dist = paw.sub(shoulder).len();
                    let tight_len = (reach_dist * 0.515).max(base_l + 0.3);
                    let swat_blend = (w_clamped + whip * 0.6 + s_clamped).clamp(0.0, 1.0);
                    l1 = lerp(l1, tight_len, swat_blend);
                    l2 = lerp(l2, tight_len, swat_blend);

                    let wave_bend = Vec3::new(-0.15, -0.95, side * 0.25);
                    bend_dir = bend_dir.lerp(wave_bend, w_clamped * (1.0 - s_clamped));

                    let wave_tip = Vec3::new(0.18, 0.28, side * 1.50);
                    paw_tip_dir = paw_tip_dir.lerp(wave_tip, w_clamped * (1.0 - s_clamped));
                }

                let knee = solve_two_bone_ik(shoulder, paw, l1, l2, bend_dir);
                let knee = knee.lerp(Vec3::new(0.0, 12.5 + jump_y, side * 3.8), roll_blend);
                let paw_tip =
                    paw.add(paw_tip_dir.scale((1.0 - roll_blend) * (1.0 - flop_kick * 0.6)));
                legs_local[i] = LegPose {
                    shoulder: shoulder.lerp(Vec3::new(0.0, 14.0 + jump_y, side * 4.0), roll_blend),
                    knee,
                    hock: None,
                    paw,
                    paw_tip,
                    radius: lerp(if is_mc { 3.72 } else { 3.95 }, 3.4, roll_blend),
                };
            } else {
                let stride_total = walk_dx + trot_dx + run_dx;
                let lift_total = walk_dy + trot_dy + run_dy;
                let hip = Vec3::new(
                    -half_len + 1.4,
                    pelvis_y - 1.4,
                    side * 6.0 + spine_turn_curve * 0.35,
                );
                let stifle = Vec3::new(
                    hip.x + lerp(2.8, 6.2, sit) + stride_total * 0.32,
                    (hip.y - lerp(6.0, 1.4, sit) * mc_leg + lift_total * 0.42).max(6.8),
                    hip.z,
                );
                let hock_bend = Vec3::new(-1.0, 0.20, side * 0.06);
                let mut hock = solve_two_bone_ik(stifle, paw, 7.6 * mc_leg, 7.2 * mc_leg, hock_bend);
                if sit > 0.01 {
                    let sit_hock = Vec3::new(hip.x - 3.2, 4.2, hip.z);
                    hock = hock.lerp(sit_hock, sit * 0.90);
                }
                let stifle_final =
                    stifle.lerp(Vec3::new(0.0, 12.8 + jump_y, side * 3.8), roll_blend);
                let hock_final = hock.lerp(Vec3::new(-1.5, 11.4 + jump_y, side * 3.8), roll_blend);
                let paw_fwd = lerp(2.8, 0.0, roll_blend) * (1.0 - flop_kick * 0.6);
                let paw_tip = paw.add(Vec3::new(paw_fwd, -0.3 * (1.0 - roll_blend), 0.0));

                legs_local[i] = LegPose {
                    shoulder: hip.lerp(Vec3::new(0.0, 14.0 + jump_y, side * 4.0), roll_blend),
                    knee: stifle_final,
                    hock: Some(hock_final),
                    paw,
                    paw_tip,
                    radius: lerp(if is_mc { 3.65 } else { 3.85 }, 3.4, roll_blend),
                };
            }
        }

        // 12-segment organic feline tail
        let mut tail_local = [Vec3::default(); 12];
        let tail_root_stand = Vec3::new(
            -half_len + 0.4 + swat_lunge_x * 0.3,
            pelvis_y + 0.4,
            -curl_z * 0.42 + spine_turn_curve * 0.45 + leap_wiggle,
        );
        let tail_root_belly = Vec3::new(-8.2, 11.6 + jump_y, 0.0);
        tail_local[0] = tail_root_stand.lerp(tail_root_belly, roll_blend);
        let tail_wrap = smoothstep(0.08, 1.0, lie * 0.38 + sleep * 0.62);
        let seg_len = lerp(lerp(4.25, 2.75, tail_wrap), 3.35, roll_blend);
        let sleep_still = (1.0 - tail_wrap).clamp(0.0, 1.0);

        for i in 1..12 {
            let frac = i as f32 / 11.0;
            let flex = frac * frac;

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
            let run_side_whip = ((self.tail_phase * 1.35 - frac * 3.6).sin() * (0.10 + flex * 0.42)
                + (self.gait_phase * 2.0 * PI - frac * 2.9).cos() * flex * 0.24)
                * self.run_blend
                * sleep_still;

            let spring_bend = if frac < 0.5 {
                lerp(self.tail_sway, self.tail_mid_lag, frac * 2.0) * (0.42 + frac * 0.85)
            } else {
                lerp(self.tail_mid_lag, self.tail_tip_lag, (frac - 0.5) * 2.0)
                    * (0.88 + flex * 0.65)
            } * sleep_still;

            let sit_calm = sit * (1.0 - tail_wrap);
            let sit_curl = sit_calm * smoothstep(0.15, 1.0, frac) * 0.38
                + spine_turn_curve * 0.08 * frac * sleep_still;

            // Fluid delayed S-wave hunting tail during JumpPrep butt-wiggle (NO rigid flagpole!)
            let prep_tail_wave =
                (leap_prep_timer * 25.0 - frac * 4.2).sin() * (0.20 + flex * 0.92) * leap_prep;
            let awake_side = ((spring_bend
                + slow_drift * (0.25 + frac * 0.75)
                + primary_wave
                + gentle_tip
                + run_side_whip)
                * (1.0 - sit_calm * 0.82)
                + sit_curl)
                * (1.0 - swat_tail_snap_up * 0.85)
                * (1.0 - leap_prep * 0.70)
                + swat_tail_side * (0.35 + frac * 0.75)
                + prep_tail_wave;
            let sleep_side = 1.30 + frac * 2.35;
            let normal_side = lerp(awake_side, sleep_side, tail_wrap);

            let tip_wander =
                ((self.tail_tip_phase * 0.52 - frac * 3.1).sin() * 0.55 - 0.18) * sleep_still;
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
            // Low coiled stalking tail arc during JumpPrep with fluid bobbing tip
            let prep_stalk_arc = lerp(-0.34, 0.42, smoothstep(0.32, 1.0, frac))
                + (leap_prep_timer * 18.0 - frac * 3.5).cos() * flex * 0.22;
            let base_arc = lerp(relaxed_arc, run_arc, self.run_blend);
            let base_arc = lerp(base_arc, sit_floor_arc, rest_floor);
            let base_arc = lerp(base_arc, stretch_tail_arc, stretch_tail);
            let base_arc = lerp(base_arc, snap_up_arc, swat_tail_snap_up);
            let base_arc = lerp(base_arc, prep_stalk_arc, leap_prep);
            let soft_bob_ripple = (self.tail_phase * 0.85 - frac * 3.2).cos()
                * (0.09 + flex * 0.22)
                * sleep_still
                * (1.0 - rest_floor * 0.85);
            let lift_now =
                if rest_floor > 0.45 || swat_tail_snap_up > 0.3 || stretch_tail > 0.3 || leap_prep > 0.3 {
                    1.0
                } else {
                    let base_lift = (self.tail_lift - swat_tail_balance * 0.65).clamp(0.04, 1.02);
                    lerp(
                        base_lift,
                        1.0,
                        self.run_blend.max(rest_floor).max(stretch_tail),
                    )
                };
            let awake_pitch = base_arc * lift_now * (1.0 - flop_kick * 0.85)
                + soft_bob_ripple * (1.0 - self.run_blend * 0.30);
            let sleep_pitch = lerp(-0.34, 0.0, smoothstep(0.0, 0.42, frac));
            let normal_pitch = lerp(awake_pitch, sleep_pitch, tail_wrap);

            let tip_first = smoothstep(0.0, 0.85, roll_blend * 1.18 - (1.0 - frac) * 0.16);
            let belly_pitch = -1.35 - (i as f32) * 0.30;
            let belly_side = 0.08 * (frac * PI).sin();

            let pitch = lerp(normal_pitch, belly_pitch, tip_first);
            let side_bend = lerp(normal_side, belly_side, tip_first);

            let dx = -pitch.cos() * side_bend.cos() * seg_len;
            let dy = pitch.sin() * seg_len;
            let dz = side_bend.sin() * seg_len;

            let mut p = tail_local[i - 1].add(Vec3::new(dx, dy, dz));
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
        let look_down_bias = (-self.head_pitch * 1.45).clamp(0.0, 0.36);
        let eye_look = if to_cur.len() > 8.0 {
            let n = to_cur.normalized();
            Vec2::new(n.x * 0.92, (n.y * 0.50 + look_down_bias).clamp(-0.65, 0.82))
        } else {
            Vec2::new(0.0, look_down_bias)
        };

        let shadow_scale = (1.0 - (run_hop + jump_y) * 0.013).clamp(0.46, 1.15);
        let fx_yarn = if self.yarn_alpha > 0.02 {
            let yarn_local = Vec3::new(half_len + 20.5, 9.6, 0.0);
            Some((xform(yarn_local), self.yarn_angle, self.yarn_alpha, total_yaw))
        } else {
            None
        };

        let fx_skids: Vec<(Vec2, Vec2, f32, f32)> = self
            .skids
            .iter()
            .filter_map(|sk| {
                let off = sk.world_pos.sub(self.pos);
                if off.len() > 148.0 {
                    return None;
                }
                let progress = (sk.age / sk.duration).clamp(0.0, 1.0);
                let alpha = if progress < 0.55 {
                    1.0
                } else {
                    (1.0 - (progress - 0.55) / 0.45).clamp(0.0, 1.0)
                };
                Some((off, sk.dir, progress, alpha))
            })
            .collect();

        let mut fx_scratches: Vec<ScratchSeg> = Vec::new();
        let node_count = self.scratch_nodes.len();
        if node_count >= 2 {
            let fade_of = |age: f32, dur: f32| -> f32 {
                let p = (age / dur).clamp(0.0, 1.0);
                if p < 0.62 {
                    1.0
                } else {
                    (1.0 - (p - 0.62) / 0.38).clamp(0.0, 1.0)
                }
            };
            for i in 0..node_count - 1 {
                let n0 = self.scratch_nodes[i];
                let n1 = self.scratch_nodes[i + 1];
                if n0.stroke_id != n1.stroke_id {
                    continue;
                }
                let a = n0.world_pos.sub(self.pos);
                let b = n1.world_pos.sub(self.pos);
                if a.len() > 210.0 && b.len() > 210.0 {
                    continue;
                }
                fx_scratches.push(ScratchSeg {
                    a,
                    b,
                    perp_a: n0.perp,
                    perp_b: n1.perp,
                    alpha_a: fade_of(n0.age, n0.duration),
                    alpha_b: fade_of(n1.age, n1.duration),
                    node_id: n0.node_id,
                });
            }
        }

        let fx_crumbs: Vec<CrumbRender> = self
            .cardboard_crumbs
            .iter()
            .filter_map(|c| {
                let off = c.world_pos.sub(self.pos);
                if off.len() > 260.0 {
                    return None;
                }
                let p = (c.age / c.duration).clamp(0.0, 1.0);
                let alpha = if p < 0.65 {
                    1.0
                } else {
                    (1.0 - (p - 0.65) / 0.35).clamp(0.0, 1.0)
                };
                if alpha < 0.03 {
                    return None;
                }
                Some(CrumbRender {
                    off,
                    z: c.z,
                    angle: c.angle,
                    size: c.size,
                    color_kind: c.color_kind,
                    alpha,
                })
            })
            .collect();

        CatRigPose {
            spine,
            spine_radii,
            head,
            head_rx,
            head_ry,
            head_yaw: wrap_angle(total_yaw + self.head_yaw_rel * (1.0 - roll_blend)),
            head_pitch: self.head_pitch + somersault_pitch - roll_blend * 0.55
                + leap_prep * 0.28
                + lerp(0.18, -0.10, smoothstep(0.45, 0.95, leap_air_u)) * leap_air,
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
            fx_skids,
            fx_scratches,
            fx_crumbs,
            fx_leap_puff,
            shadow_scale,
            roll_blend,
            sleep_blend: sleep,
        }
    }
}
