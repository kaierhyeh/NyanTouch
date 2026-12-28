use std::f32::consts::PI;

use crate::math::{lerp, smoothstep, solve_two_bone_ik, wrap_angle, Vec2, Vec3};
use crate::species::PawSide;

use super::controller::RedPandaController;
use super::{RedPandaEyeMode, RedPandaLeg, RedPandaRigPose, RedPandaState};

impl RedPandaController {
    pub fn evaluate_pose(&self) -> RedPandaRigPose {
        let t = self.time;
        let breath = (t * 2.5).sin();

        let sit = self.sit_blend;
        let sleep = self.sleep_blend;
        let threat = self.threat_blend;
        let walk = self.walk_blend;
        let trot = self.trot_blend;
        let move_blend = (walk + trot).clamp(0.0, 1.0);

        let mut total_yaw = self.yaw;
        let mut jump_y = 0.0_f32;
        let mut swipe_l = (0.0_f32, 0.0_f32); // (windup, strike)
        let mut swipe_r = (0.0_f32, 0.0_f32);
        let mut swipe_pitch = 0.0_f32;
        let mut threat_spark = 0.0_f32;
        let mut mouth_open = 0.0_f32;
        let mut fx_impact = None;
        let mut fx_chirp = None;

        let mut eye_mode = if sleep > 0.72 {
            RedPandaEyeMode::Sleep
        } else if self.blink_timer > self.next_blink && threat < 0.25 {
            RedPandaEyeMode::Blink
        } else {
            RedPandaEyeMode::Open
        };

        match self.state {
            RedPandaState::StandingThreat {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                // Energetic little startle hop on initial rear-up!
                if u < 0.22 {
                    jump_y = ((u / 0.22) * PI).sin() * 4.5;
                }
                let spark_env = smoothstep(0.10, 0.22, u) * (1.0 - smoothstep(0.76, 0.90, u));
                threat_spark = spark_env;
                mouth_open = spark_env * (0.55 + 0.15 * (t * 14.0).sin().abs());
                eye_mode = RedPandaEyeMode::FierceCute;
            }
            RedPandaState::PawSwipe {
                side,
                timer,
                duration,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let windup = if u < 0.30 {
                    smoothstep(0.0, 0.30, u)
                } else {
                    1.0 - smoothstep(0.30, 0.50, u)
                };
                let strike = if u < 0.34 {
                    0.0
                } else if u < 0.52 {
                    smoothstep(0.34, 0.52, u)
                } else {
                    1.0 - smoothstep(0.52, 1.0, u)
                };
                jump_y = (u * PI).sin() * 4.2;
                swipe_pitch = windup * 0.16 - strike * 0.10;
                match side {
                    PawSide::Left => swipe_l = (windup, strike),
                    PawSide::Right => swipe_r = (windup, strike),
                    PawSide::Both => {
                        swipe_l = (windup, strike);
                        swipe_r = (windup, strike);
                    }
                }
                eye_mode = RedPandaEyeMode::Happy;
                if u > 0.38 && u < 0.78 {
                    let alpha = 1.0 - (u - 0.38) / 0.40;
                    let side_z = match side {
                        PawSide::Left => -8.0,
                        PawSide::Right => 8.0,
                        PawSide::Both => 0.0,
                    };
                    fx_impact = Some((Vec3::new(26.0, 14.0, side_z), alpha));
                }
            }
            RedPandaState::SpinHop {
                timer, duration, ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                jump_y = (u * PI).sin() * 14.5;
                eye_mode = RedPandaEyeMode::Happy;
            }
            RedPandaState::Chirp {
                timer,
                duration,
                loud,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                let env = smoothstep(0.0, 0.16, u) * (1.0 - smoothstep(0.75, 1.0, u));
                mouth_open = env * if loud { 0.85 } else { 0.45 };
                jump_y = (u * PI).sin() * 3.0;
                fx_chirp = Some((env, loud));
                if env > 0.35 && loud {
                    eye_mode = RedPandaEyeMode::Happy;
                }
            }
            RedPandaState::Loading => {
                jump_y = (t * 5.2).sin().abs() * 2.2;
            }
            _ => {}
        }

        // Bouncy plush quadruped gait wave
        let walk_bob = walk * 2.0 * (self.gait_phase * 4.0 * PI).sin().abs();
        let trot_bob = trot * 3.4 * (self.gait_phase * 2.0 * PI).sin().abs();
        let gait_sway =
            (self.gait_phase * 2.0 * PI).sin() * (walk * 1.9 + trot * 2.6) * (1.0 - threat);
        let spine_turn =
            self.turn_bend * (1.0 - sleep) * (1.0 - sit * 0.6) * (1.0 - threat * 0.85);

        // --- Spine (5 nodes from pelvis p0 -> chest p4) ---
        let half_len = 12.6
            * (1.0 + trot * 0.08)
            * lerp(1.0, 0.58, sit)
            * lerp(1.0, 0.68, sleep);
        let curl_z = sleep * 6.5;

        let pelvis_y_quad = lerp(17.6, 11.2, sit);
        let pelvis_y_quad = lerp(pelvis_y_quad, 9.6, sleep) + walk_bob * 0.6 + trot_bob * 0.75 + jump_y;

        let chest_y_quad = lerp(17.8, 22.8, sit);
        let chest_y_quad = lerp(chest_y_quad, 10.2, sleep)
            + breath * (0.4 + sleep * 0.55)
            + walk_bob
            + trot_bob
            + jump_y
            + swipe_pitch * 10.0;

        let q_p0 = Vec3::new(
            -half_len,
            pelvis_y_quad,
            curl_z * 0.25 + spine_turn * 0.4 - gait_sway * 0.5,
        );
        let q_p4 = Vec3::new(
            half_len,
            chest_y_quad,
            -curl_z * 0.15 + spine_turn * 0.5 + gait_sway * 0.45,
        );
        let q_mid_y = (pelvis_y_quad + chest_y_quad) * 0.5 + lerp(1.0, 2.2, sit) + sleep * 0.8;
        let q_p2 = Vec3::new(
            0.0,
            q_mid_y,
            -curl_z * 0.65 - spine_turn * 0.25 + gait_sway * 0.15,
        );
        let q_p1 = q_p0.lerp(q_p2, 0.5).add(Vec3::new(0.0, 0.5, 0.0));
        let q_p3 = q_p2.lerp(q_p4, 0.5).add(Vec3::new(0.0, 0.4, 0.0));

        // Upright bipedal Standing Threat spine!
        let threat_sway = (t * 5.4).sin() * 2.2 * threat;
        let t_p0 = Vec3::new(-3.2, 13.6 + jump_y, threat_sway * 0.15);
        let t_p1 = Vec3::new(-1.5, 19.2 + jump_y, threat_sway * 0.32);
        let t_p2 = Vec3::new(0.3, 25.0 + jump_y, threat_sway * 0.52);
        let t_p3 = Vec3::new(1.8, 30.8 + jump_y, threat_sway * 0.72);
        let t_p4 = Vec3::new(2.8, 35.8 + jump_y + breath * 0.45, threat_sway * 0.92);

        let spine_local = [
            q_p0.lerp(t_p0, threat),
            q_p1.lerp(t_p1, threat),
            q_p2.lerp(t_p2, threat),
            q_p3.lerp(t_p3, threat),
            q_p4.lerp(t_p4, threat),
        ];

        // Plump fluffy red panda torso radii (slightly puffier chest/belly during StandingThreat!)
        let puff = threat * 1.3 + sleep * 0.8;
        let spine_radii = [
            10.8 + sleep * 0.6 + threat * 0.7,
            10.6 + puff * 0.7,
            10.5 + puff * 1.0,
            10.8 + puff * 0.9,
            10.3 + puff * 0.6,
        ];

        // --- Head ---
        let head_x_off = lerp(lerp(5.2, 2.8, sit), 1.8, sleep);
        let head_y_off = lerp(lerp(10.6, 11.8, sit), 4.2, sleep);
        let head_quad = Vec3::new(
            q_p4.x + head_x_off,
            q_p4.y + head_y_off + breath * 0.25,
            q_p4.z + curl_z * 0.50 + spine_turn * 0.7,
        );
        let head_threat = Vec3::new(
            4.2,
            48.2 + jump_y + breath * 0.40,
            threat_sway * 1.15,
        );
        let head_local = head_quad.lerp(head_threat, threat);

        // Chubby fluffy red panda head (slightly wider & rounder cheeks)
        let head_rx = 16.4 + threat * 0.6;
        let head_ry = 14.0 + threat * 0.3;

        // --- Rounded Fluffy Red Panda Ears (nestled cleanly on upper-outer crown) ---
        let ear_twitch = if (t * 1.1).sin() > 0.95 && sleep < 0.4 {
            (t * 26.0).sin() * 0.14
        } else {
            0.0
        };
        let ear_perk = threat * 1.1;
        let ear_radii = [5.4, 4.9, 4.2];

        let make_ear = |side: f32| -> [Vec3; 3] {
            let yaw_rel = self.head_yaw_rel * (1.0 - sleep * 0.5);
            let tilt = self.head_tilt_roll;
            let nod = self.head_pitch * 0.35;
            let pts = [
                Vec3::new(-2.4, 9.2, side * 8.4),
                Vec3::new(
                    -3.2,
                    13.6 + ear_perk * 0.5 - sleep * 0.4,
                    side * (10.2 + ear_twitch * 1.4),
                ),
                Vec3::new(
                    -3.8,
                    16.8 + ear_perk - sleep * 0.8,
                    side * (11.2 + ear_twitch * 2.2),
                ),
            ];
            [
                head_local.add(pts[0].rotate_z(nod).rotate_x(tilt).rotate_y(yaw_rel)),
                head_local.add(pts[1].rotate_z(nod).rotate_x(tilt).rotate_y(yaw_rel)),
                head_local.add(pts[2].rotate_z(nod).rotate_x(tilt).rotate_y(yaw_rel)),
            ]
        };
        let ear_l_local = make_ear(-1.0);
        let ear_r_local = make_ear(1.0);

        // --- Legs (FL, FR, BL, BR) ---
        let walk_offsets = [0.75_f32, 0.25, 0.00, 0.50];
        let trot_offsets = [0.00_f32, 0.50, 0.50, 0.00];
        let mut legs_local = [RedPandaLeg::default(); 4];

        for i in 0..4 {
            let is_front = i < 2;
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };

            let sh_quad = if is_front {
                Vec3::new(q_p4.x - 1.5, q_p4.y - 2.4, side * 6.4 + spine_turn * 0.35)
            } else {
                Vec3::new(q_p0.x + 1.8, q_p0.y - 1.8, side * 6.6 + spine_turn * 0.30)
            };
            let sh_threat = if is_front {
                Vec3::new(2.6, 33.8 + jump_y, side * 8.4 + threat_sway * 0.90)
            } else {
                Vec3::new(-2.4, 13.0 + jump_y, side * 7.8 + threat_sway * 0.15)
            };
            let shoulder = sh_quad.lerp(sh_threat, threat);

            // Quadruped walk/trot stride
            let w_ph = (self.gait_phase + walk_offsets[i]) % 1.0;
            let (w_stride, w_lift) = if w_ph < 0.40 {
                let u = w_ph / 0.40;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                let u = (w_ph - 0.40) / 0.60;
                (lerp(1.0, -1.0, u), 0.0)
            };
            let t_ph = (self.gait_phase + trot_offsets[i]) % 1.0;
            let (t_stride, t_lift) = if t_ph < 0.48 {
                let u = t_ph / 0.48;
                (lerp(-1.0, 1.0, smoothstep(0.0, 1.0, u)), (u * PI).sin())
            } else {
                let u = (t_ph - 0.48) / 0.52;
                (lerp(1.0, -1.0, u), 0.0)
            };

            let stride_dx = (w_stride * 7.8 * walk + t_stride * 11.0 * trot) * (1.0 - threat);
            let stride_dy = (w_lift * 4.8 * walk + t_lift * 6.4 * trot) * (1.0 - threat);

            let mut paw_quad = if is_front {
                let bx = q_p4.x + lerp(1.0, 4.4, sit) + stride_dx;
                let by = 3.6 + stride_dy + jump_y * 0.65;
                let bz = side * lerp(6.6, 5.2, sit) + spine_turn * 0.35;
                Vec3::new(bx, by, bz)
            } else {
                let bx = q_p0.x + lerp(1.2, 4.8, sit) + stride_dx;
                let by = 3.6 + stride_dy + jump_y * 0.65;
                let bz = side * lerp(6.8, 8.0, sit) + spine_turn * 0.30;
                Vec3::new(bx, by, bz)
            };

            // Tucked paws in curled sleep
            if sleep > 0.01 {
                let sleep_paw = if is_front {
                    Vec3::new(q_p4.x + 1.5, 3.8, side * 3.8 + curl_z * 0.45)
                } else {
                    Vec3::new(q_p0.x + 3.2, 3.8, side * 5.2 - curl_z * 0.35)
                };
                paw_quad = paw_quad.lerp(sleep_paw, sleep);
            }

            // Playful single-paw swipe override
            let (sw_wind, sw_strike) = if is_front {
                if side < 0.0 {
                    swipe_l
                } else {
                    swipe_r
                }
            } else {
                (0.0, 0.0)
            };
            if is_front && (sw_wind > 0.001 || sw_strike > 0.001) {
                let wind_p = Vec3::new(q_p4.x + 3.0, q_p4.y + 12.0, side * 14.0);
                let strike_p = Vec3::new(q_p4.x + 16.5, 11.5, side * 3.2);
                paw_quad = paw_quad
                    .lerp(wind_p, sw_wind.clamp(0.0, 1.0))
                    .lerp(strike_p, sw_strike.clamp(0.0, 1.0));
            }

            // Standing Threat Pose paws!
            let paw_threat = if is_front {
                // BOTH front paws raised HIGH & WIDE overhead above head/chest level!
                let wave = (t * 6.8 + side * 0.7).sin() * 1.8;
                Vec3::new(
                    5.2 + wave * 0.3,
                    57.5 + jump_y + wave,
                    side * 20.5 + threat_sway * 1.25,
                )
            } else {
                // Sturdy wide-planted hind feet supporting the upright stance
                Vec3::new(2.2, 3.6 + jump_y * 0.35, side * 9.4)
            };

            let paw = paw_quad.lerp(paw_threat, threat);

            if is_front {
                let mut l1 = 8.4;
                let mut l2 = 8.4;
                let reach = paw.sub(shoulder).len();
                let need_len = (reach * 0.525).max(8.4);
                let arm_ext = (threat + sw_wind + sw_strike).clamp(0.0, 1.0);
                l1 = lerp(l1, need_len, arm_ext);
                l2 = lerp(l2, need_len, arm_ext);

                let bend_quad = Vec3::new(-1.0, 0.15, side * 0.15);
                let bend_threat = Vec3::new(-0.35, -0.82, side * 0.65);
                let bend_dir = bend_quad.lerp(bend_threat, threat);
                let knee = solve_two_bone_ik(shoulder, paw, l1, l2, bend_dir);

                let tip_quad = Vec3::new(2.6, -0.35, 0.0);
                let tip_threat = Vec3::new(1.4, 2.8, side * 2.2);
                let paw_tip = paw.add(tip_quad.lerp(tip_threat, threat));

                legs_local[i] = RedPandaLeg {
                    shoulder,
                    knee,
                    hock: None,
                    paw,
                    paw_tip,
                    radius: lerp(4.45, 4.75, threat),
                    pad_spread: threat,
                };
            } else {
                let hip = shoulder;
                let stifle_quad = Vec3::new(
                    hip.x + lerp(2.6, 5.8, sit) + stride_dx * 0.3,
                    (hip.y - lerp(5.2, 1.6, sit) + stride_dy * 0.4).max(6.4),
                    hip.z,
                );
                let stifle_threat = Vec3::new(hip.x + 4.4, 8.8 + jump_y * 0.5, side * 9.2);
                let stifle = stifle_quad.lerp(stifle_threat, threat);

                let hock_quad = solve_two_bone_ik(
                    stifle,
                    paw,
                    6.8,
                    6.5,
                    Vec3::new(-1.0, 0.20, side * 0.08),
                );
                let hock_threat = Vec3::new(hip.x - 1.2, 5.2 + jump_y * 0.4, side * 9.2);
                let hock = hock_quad.lerp(hock_threat, threat);

                let tip_dir = Vec3::new(lerp(2.8, 4.0, threat), -0.30, side * threat * 1.4);
                legs_local[i] = RedPandaLeg {
                    shoulder: hip,
                    knee: stifle,
                    hock: Some(hock),
                    paw,
                    paw_tip: paw.add(tip_dir),
                    radius: 4.55,
                    pad_spread: 0.0,
                };
            }
        }

        // --- Signature 14-Node Plush Ringed Long Tail ---
        let mut tail_local = [Vec3::default(); 14];
        let tail_root = spine_local[0].add(Vec3::new(-2.0, -0.6, 0.0));
        tail_local[0] = tail_root;

        let seg_len = lerp(4.15, 3.65, sleep);
        let sway = self.tail_sway * (1.0 - sleep) * (1.0 - threat * 0.65);

        // Compute quadruped/sit/threat tail chain vs curled sleep pillow tail, then blend smoothly!
        let mut tail_active = [Vec3::default(); 14];
        tail_active[0] = tail_root;
        for i in 1..14 {
            let f = i as f32 / 13.0;

            // Default buoyant plush trailing tail behind rump
            let wave_z = (self.tail_phase * 2.0 - f * 2.6).sin() * (2.6 + f * 7.2) * (1.0 - sit * 0.65)
                + sway * (4.0 + f * 10.5)
                - spine_turn * (0.4 + f * 1.1);
            let arch_y = (f * PI).sin() * 5.2 - f * 4.8 + move_blend * 2.5;
            let quad_dir = Vec3::new(
                -1.0,
                (arch_y * 0.14).clamp(-0.45, 0.45),
                (wave_z * 0.08).clamp(-0.65, 0.65),
            )
            .normalized();

            // Sitting tail: sweeps gracefully around the right/near side along the floor
            let sit_ang = PI + f * 1.85;
            let sit_dir = Vec3::new(sit_ang.cos(), -0.22 * (1.0 - f), sit_ang.sin()).normalized();

            // Standing Threat tail: propped smoothly down & behind as a sturdy tripod balance prop,
            // sweeping slightly sideways so its plush rings peek out visibly even in front view!
            let prop_y = if f < 0.35 { -0.45 } else { -0.04 };
            let prop_z = 0.28 + f * 0.52 + (t * 4.5 - f * 2.0).sin() * 0.08;
            let threat_dir = Vec3::new(-0.92, prop_y, prop_z).normalized();

            let dir = quad_dir
                .lerp(sit_dir, sit)
                .lerp(threat_dir, threat)
                .normalized();

            let mut next_p = tail_active[i - 1].add(dir.scale(seg_len));
            // Keep tail plushly above the floor plane (tail radius ~7-8, so center >= 6.8)
            next_p.y = next_p.y.max(6.8 + jump_y * 0.3);
            tail_active[i] = next_p;
        }

        // Curled Sleep tail: wraps visibly around the FOREGROUND (+Z) of the curled body
        // and tucks snugly right under the sleeping cheek/chin like a lush ringed pillow!
        let mut tail_sleep = [Vec3::default(); 14];
        tail_sleep[0] = tail_root;
        for i in 1..14 {
            let f = i as f32 / 13.0;
            // Sweep from rump (-X, +Z) around the foreground (+Z = +18) to beside/under the chin (+X, +Z)
            let theta = lerp(2.85, 0.25, f);
            let rx = 18.5;
            let rz = 16.5;
            let cx = 0.0;
            let cz = 2.0;
            let tx = cx + theta.cos() * rx;
            let tz = cz + theta.sin() * rz;
            let ty = lerp(7.8, 9.8, smoothstep(0.25, 1.0, f)) + breath * 0.25 * f;
            tail_sleep[i] = Vec3::new(tx, ty, tz);
        }

        for i in 1..14 {
            tail_local[i] = tail_active[i].lerp(tail_sleep[i], sleep);
        }

        // Transform local skeleton into world space by rotating around Y by `total_yaw`
        if matches!(self.state, RedPandaState::SpinHop { .. }) {
            total_yaw = self.yaw;
        }
        let rot = |p: Vec3| p.rotate_y(total_yaw);

        let mut spine = [Vec3::default(); 5];
        for i in 0..5 {
            spine[i] = rot(spine_local[i]);
        }
        let head = rot(head_local);
        let ear_l = [rot(ear_l_local[0]), rot(ear_l_local[1]), rot(ear_l_local[2])];
        let ear_r = [rot(ear_r_local[0]), rot(ear_r_local[1]), rot(ear_r_local[2])];

        let mut legs = [RedPandaLeg::default(); 4];
        for i in 0..4 {
            legs[i] = RedPandaLeg {
                shoulder: rot(legs_local[i].shoulder),
                knee: rot(legs_local[i].knee),
                hock: legs_local[i].hock.map(rot),
                paw: rot(legs_local[i].paw),
                paw_tip: rot(legs_local[i].paw_tip),
                radius: legs_local[i].radius,
                pad_spread: legs_local[i].pad_spread,
            };
        }

        let mut tail = [Vec3::default(); 14];
        for i in 0..14 {
            tail[i] = rot(tail_local[i]);
        }

        let fx_impact_world = fx_impact.map(|(p, a)| (rot(p), a));

        let head_yaw = wrap_angle(total_yaw + self.head_yaw_rel * (1.0 - sleep * 0.55));
        let eye_look = Vec2::new(
            (self.head_yaw_rel * 0.9).clamp(-1.0, 1.0),
            (-self.head_pitch * 1.4).clamp(-0.7, 0.7),
        );

        let shadow_scale = (1.0 - jump_y * 0.018).clamp(0.60, 1.05);

        RedPandaRigPose {
            spine,
            spine_radii,
            body_yaw: total_yaw,
            head,
            head_rx,
            head_ry,
            head_yaw,
            head_pitch: self.head_pitch + swipe_pitch * 0.6,
            head_roll: self.head_tilt_roll,
            ear_l,
            ear_r,
            ear_radii,
            legs,
            tail,
            eye_mode,
            eye_look,
            mouth_open,
            threat_blend: threat,
            threat_spark,
            sleep_blend: sleep,
            fx_phase: t,
            fx_zzz: smoothstep(0.75, 1.0, sleep),
            fx_loading: self.loading_blend,
            fx_impact: fx_impact_world,
            fx_chirp,
            shadow_scale,
        }
    }
}
