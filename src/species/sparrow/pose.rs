use std::f32::consts::PI;

use crate::math::{lerp, smoothstep, Vec2, Vec3};

use super::controller::SparrowController;
use super::{FootPose, SparrowEyeMode, SparrowPose, SparrowState, SparrowVariant, WingPose};

impl SparrowController {
    /// Evaluates the full 3D sparrow anatomy, wings, dainty feet, beak, and FX for the current frame.
    pub fn evaluate_pose(&self) -> SparrowPose {
        let puff = self.puff_blend.clamp(0.0, 1.0);
        let hop_b = self.hop_blend.clamp(0.0, 1.0);
        let flap_b = self.flap_blend.clamp(0.0, 1.0);
        let load_b = self.loading_blend.clamp(0.0, 1.0);

        // Extract action-specific envelopes
        let mut peck_strike = 0.0_f32;
        let mut peck_tilt = 0.0_f32;
        let mut roll_angle = 0.0_f32;
        let mut roll_tuck = 0.0_f32;
        let mut roll_lines = 0.0_f32;
        let mut roll_dir = 1.0_f32;
        let mut chirp_env = 0.0_f32;
        let mut chirp_hop = 0.0_f32;
        let mut fx_chirp = None;

        match self.state {
            SparrowState::Peck {
                timer,
                duration,
                tilt_sign,
                ..
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                peck_strike = if u < 0.42 {
                    smoothstep(0.0, 0.42, u)
                } else {
                    1.0 - smoothstep(0.42, 0.96, u)
                };
                let env = smoothstep(0.0, 0.16, u) * (1.0 - smoothstep(0.80, 1.0, u));
                peck_tilt = tilt_sign * env;
            }
            SparrowState::Roll {
                turns,
                speed,
                tuck,
                finishing,
                ..
            } => {
                roll_tuck = tuck.clamp(0.0, 1.0);
                // Negative Z rotation tumbles forward head-over-heels in local +X facing frame
                roll_angle = -turns * 2.0 * PI;
                roll_dir = if speed >= 0.0 { 1.0 } else { -1.0 };
                if !finishing {
                    roll_lines = (speed.abs() / 1.8).clamp(0.0, 1.0) * roll_tuck;
                }
            }
            SparrowState::Chirp {
                timer,
                duration,
                loud,
            } => {
                let u = (timer / duration).clamp(0.0, 1.0);
                chirp_env = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.78, 1.0, u));
                // Two cute joyful little bounces while chirping!
                let bounce_u = (u * 2.0).fract();
                chirp_hop = (bounce_u * PI).sin() * 11.5 * chirp_env;
                fx_chirp = Some((chirp_env, loud));
            }
            _ => {}
        }

        // Hopping arc & squash-stretch
        let (hop_y_raw, hop_sq_y, hop_tuck) = self.hop_arc_metrics();
        let hop_y = hop_y_raw * hop_b;

        // Loading subtle curious perch bob
        let load_bob = ((self.time * 5.2).sin().max(0.0)) * 4.5 * load_b;

        // Asymmetric avian wingbeat phase: crisp 42% power downstroke + 58% tucked recovery upstroke!
        // Remaps uniform `flap_phase` (0..1) into an organic smooth phase `wing_theta` (0..2*PI)
        // where downstroke sweeps from +PI/2 -> -PI/2 rapidly and upstroke recovers gracefully.
        let p = self.flap_phase.rem_euclid(1.0);
        let wing_theta = if p < 0.42 {
            // Power downstroke: top (+PI/2) -> bottom (-PI/2)
            let u = p / 0.42;
            PI * 0.5 + u * PI
        } else {
            // Tucked upstroke recovery: bottom (3*PI/2) -> top (5*PI/2)
            let u = (p - 0.42) / 0.58;
            PI * 1.5 + u * PI
        };
        let flap_wave = wing_theta.sin();
        // Downstroke aerodynamic lift lifts the round body softly on each beat!
        let flap_hover_bob = -flap_wave * 2.8 * flap_b;
        let airborne_y = hop_y + (self.hover_height + flap_hover_bob).max(0.0) * flap_b + chirp_hop + load_bob;

        // Gentle breathing (deeper & slower in mochi puff-ball sleep!)
        let breath_rate = lerp(2.8, 1.75, puff);
        let breath = (self.time * breath_rate).sin();
        let breath_amp = lerp(0.018, 0.048, puff);

        // Squash & stretch (volume-preserving, extra plump bottom-heavy "球球啾" mochi roundness!)
        let mut sy = lerp(0.94, hop_sq_y, hop_b) + breath * breath_amp;
        if chirp_env > 0.05 {
            sy += (chirp_hop / 11.5) * 0.07 - 0.03 * chirp_env;
        }
        // In mochi puff-ball sleep, squish softly down & widen outward into a round squishy mochi!
        sy = lerp(sy, 0.85 + breath * 0.044, puff);
        let sxz = (1.0 / sy.sqrt()).clamp(0.92, 1.20);
        let sx = lerp(sxz * 1.05, sxz * 1.13, puff);
        let sz = lerp(sxz * 1.08, sxz * 1.16, puff);
        let squash = Vec3::new(sx, sy, sz);

        // Perched body center height (plump squishy orb sits just above its ultra-tiny
        // dark 3-toe stick feet so the delicate black toes peek cleanly underneath,
        // then settles flush onto the shadow in mochi puff-ball sleep!)
        let base_y = lerp(35.2, 23.0, puff);
        let base_y = lerp(base_y, 25.4, roll_tuck);
        let body_y = base_y + airborne_y - peck_strike * 5.2;
        let body_center = Vec3::new(0.0, body_y, 0.0);

        // Body pitch (negative dips forward/down, positive tilts chest up)
        let hop_pitch = if hop_b > 0.05 {
            // Pitch slightly up on launch, level at apex, slightly forward on descent
            ((0.46 - self.hop_phase) * 0.42).clamp(-0.18, 0.22) * hop_b
        } else {
            0.0
        };
        let glide_pitch = -0.24 * flap_b;
        let peck_pitch = -0.58 * peck_strike;
        let chirp_pitch = 0.16 * chirp_env;
        let body_pitch = (hop_pitch + glide_pitch + peck_pitch + chirp_pitch) * (1.0 - roll_tuck) + roll_angle;

        let body_roll = peck_tilt * 0.16 * (1.0 - roll_tuck);

        // Local-to-world transform for body points
        let body_to_world = |local: Vec3| -> Vec3 {
            let scaled = Vec3::new(local.x * squash.x, local.y * squash.y, local.z * squash.z);
            scaled
                .rotate_z(body_pitch)
                .rotate_x(body_roll)
                .rotate_y(self.yaw)
                .add(body_center)
        };

        // Iconic "球球啾" bottom-heavy squishy mochi droplet/orb metaball proportions:
        // plump wide lower belly smoothly tapering into a cozy rounded upper head dome!
        let ball_blend = puff.max(roll_tuck * 0.88);
        let rump_local = Vec3::new(lerp(-4.0, -2.0, ball_blend), lerp(-5.0, -2.6, ball_blend), 0.0);
        let chest_local = Vec3::new(lerp(3.8, 2.0, ball_blend), lerp(-4.8, -2.4, ball_blend), 0.0);
        let head_local = Vec3::new(
            lerp(1.6, 0.8, ball_blend) + peck_strike * 2.4,
            lerp(10.8, 5.2, ball_blend) - peck_strike * 2.0,
            0.0,
        );

        let rump_r = lerp(24.6, 28.0, puff) + roll_tuck * 2.0;
        let chest_r = lerp(25.2, 29.0, puff) + roll_tuck * 2.0;
        let head_rx = lerp(21.2, 22.6, puff) * (1.0 + roll_tuck * 0.04);
        let head_ry = lerp(19.0, 20.2, puff) * (1.0 + roll_tuck * 0.04);

        let rump_pos = body_to_world(rump_local);
        let chest_pos = body_to_world(chest_local);
        let head_pos = body_to_world(head_local);

        // Head-relative orientation (suppressed during roll so the whole ball rotates as one unit)
        let head_yaw_rel = self.head_yaw_rel * (1.0 - roll_tuck) * (1.0 - puff * 0.85);
        let head_pitch_rel = self.head_pitch_rel * (1.0 - roll_tuck) * (1.0 - puff * 0.90);
        let head_roll_rel = self.head_roll_rel * (1.0 - roll_tuck) * (1.0 - puff * 0.90);

        let head_dir_to_world = |local_dir: Vec3| -> Vec3 {
            local_dir
                .rotate_z(head_pitch_rel)
                .rotate_x(head_roll_rel)
                .rotate_y(head_yaw_rel)
                .rotate_z(body_pitch)
                .rotate_x(body_roll)
                .rotate_y(self.yaw)
        };

        // Tiny cute dark downward-pointing triangular beak nestled high-center on the plump orb
        let beak_open = if chirp_env > 0.05 {
            let chatter = 0.65 + 0.35 * (self.time * 24.0).sin().abs();
            (chirp_env * chatter).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let beak_attach = head_dir_to_world(Vec3::new(1.0, 0.02, 0.0)).normalized();
        let beak_dir = head_dir_to_world(Vec3::new(1.0, -0.40, 0.0)).normalized();
        let beak_up = head_dir_to_world(Vec3::new(0.0, 1.0, 0.0)).normalized();
        let beak_base = head_pos.add(Vec3::new(
            beak_attach.x * head_rx * 0.94,
            beak_attach.y * head_ry * 0.94,
            beak_attach.z * head_rx * 0.94,
        ));
        let beak_len = match self.variant {
            SparrowVariant::LongTailedTit => lerp(4.2, 3.5, puff),
            _ => lerp(7.2, 5.8, puff),
        };
        let jaw_spread = beak_open * 2.9;
        let beak_upper_tip = beak_base
            .add(beak_dir.scale(beak_len))
            .add(beak_up.scale(0.30 + jaw_spread * 0.60));
        let beak_lower_tip = beak_base
            .add(beak_dir.scale(beak_len * 0.82))
            .add(beak_up.scale(-0.75 - jaw_spread * 0.85));

        // Perky upturned short tail feathers (variant-specific silhouette!)
        let tail_bob = (self.time * 5.0).sin() * 0.9 * (1.0 - puff)
            + chirp_env * 3.8
            + hop_b * 2.5
            + peck_strike * 5.2;
        let tail_tuck = puff * 0.48 + roll_tuck * 0.88;
        let (tb_l, tm_l, tip_l_outer, tip_l_mid) = match self.variant {
            SparrowVariant::BarnSwallow => {
                // Deeply forked sleek swallow tail!
                let base = Vec3::new(-19.5, 4.0, 0.0);
                let mid = Vec3::new(
                    lerp(-29.5, -23.5, tail_tuck),
                    lerp(11.6 + tail_bob * 0.45, 3.2, tail_tuck),
                    0.0,
                );
                let tx = lerp(-42.5, -26.8, tail_tuck);
                let ty = lerp(21.4 + tail_bob, 5.6, tail_tuck);
                let fz = lerp(7.8, 2.8, tail_tuck);
                (
                    base,
                    mid,
                    (Vec3::new(tx, ty, -fz), Vec3::new(tx, ty, fz)),
                    Vec3::new(lerp(-32.8, -24.8, tail_tuck), lerp(14.0 + tail_bob * 0.5, 4.0, tail_tuck), 0.0),
                )
            }
            SparrowVariant::LongTailedShrike => {
                // Taller, sleeker upright-angled perky black shrike tail!
                let base = Vec3::new(-19.0, 5.2, 0.0);
                let mid = Vec3::new(
                    lerp(-27.2, -22.2, tail_tuck),
                    lerp(16.8 + tail_bob * 0.55, 6.0, tail_tuck),
                    0.0,
                );
                let tx = lerp(-35.2, -24.6, tail_tuck);
                let ty = lerp(29.8 + tail_bob, 10.2, tail_tuck);
                let fz = lerp(3.4, 1.8, tail_tuck);
                (
                    base,
                    mid,
                    (Vec3::new(tx + 0.6, ty - 0.8, -fz), Vec3::new(tx + 0.6, ty - 0.8, fz)),
                    Vec3::new(tx, ty + 0.4, 0.0),
                )
            }
            _ => {
                // Iconic short perky upturned V-notched twin-feather "球球啾" tail!
                let base = Vec3::new(-19.5, 3.6, 0.0);
                let mid = Vec3::new(
                    lerp(-28.8, -23.0, tail_tuck),
                    lerp(11.4 + tail_bob * 0.45, 3.2, tail_tuck),
                    0.0,
                );
                let tx = lerp(-38.0, -25.8, tail_tuck);
                let ty = lerp(19.6 + tail_bob, 5.6, tail_tuck);
                let fz = lerp(4.8, 2.1, tail_tuck);
                (
                    base,
                    mid,
                    (Vec3::new(tx, ty, -fz), Vec3::new(tx, ty, fz)),
                    Vec3::new(lerp(-32.6, -24.2, tail_tuck), lerp(14.8 + tail_bob * 0.5, 4.2, tail_tuck), 0.0),
                )
            }
        };
        let tail_base = body_to_world(tb_l);
        let tail_mid = body_to_world(tm_l);
        let tail_tips = [
            body_to_world(tip_l_outer.0),
            body_to_world(tip_l_mid),
            body_to_world(tip_l_outer.1),
        ];

        // Natural figure-8 avian wings:
        // - Full outstretched extension during power downstroke
        // - ~28% elbow tuck-in during upstroke recovery to reduce air drag
        // - 45° wrist/primary feather phase lag (`tip_angle`) so wingtips whip elastically instead of like a rigid board!
        let hop_flutter = if hop_b > 0.15 {
            hop_tuck * 0.24
        } else {
            0.0
        };
        let wing_spread = (flap_b + hop_flutter * 0.65).clamp(0.0, 1.0) * (1.0 - roll_tuck) * (1.0 - puff);
        let upstroke_tuck = if flap_b > 0.05 {
            // Smoothly tucks inward during upstroke (`wing_theta.cos() > 0` on recovery)
            (wing_theta.cos().max(0.0)).powf(1.2) * 0.28 * flap_b
        } else {
            0.0
        };
        let elbow_angle = if flap_b > 0.05 {
            wing_theta.sin() * 0.78 + 0.08
        } else if hop_flutter > 0.02 {
            (self.hop_phase * 4.0 * PI).sin() * 0.35 * hop_flutter
        } else {
            0.0
        };
        let tip_angle = if flap_b > 0.05 {
            // 45° (0.78 rad) elastic wrist follow-through lag!
            (wing_theta - 0.78).sin() * 0.96 + 0.05
        } else {
            elbow_angle * 1.15
        };
        let stroke_sweep_x = if flap_b > 0.05 {
            // Classic figure-8 forward reach at top of downstroke, backward push at bottom!
            wing_theta.cos() * 4.2 * flap_b
        } else {
            0.0
        };
        let flap_angle = tip_angle;

        let build_wing = |side: f32| -> WingPose {
            // Sleek compact tucked wing sloping diagonally down-back along the upper-rear flank!
            let fold_shoulder = Vec3::new(-5.5, 9.2, side * lerp(18.2, 20.8, puff));
            let fold_elbow = Vec3::new(-14.2, 4.8, side * lerp(20.6, 22.8, puff));
            let fold_tip = Vec3::new(-23.2, -1.6, side * lerp(15.2, 17.2, puff));

            // Outstretched articulated wing geometry with elbow/wrist phase lag & upstroke tuck-in!
            let (se, ce) = elbow_angle.sin_cos();
            let (st, ct) = tip_angle.sin_cos();
            let ext = 1.0 - upstroke_tuck;
            let span_mid = 16.5_f32 * ext;
            let span_outer = 17.5_f32 * (1.0 - upstroke_tuck * 0.55);
            let spread_shoulder = Vec3::new(2.5, 4.0, side * 19.5);
            let spread_elbow = Vec3::new(
                0.8 + stroke_sweep_x * 0.45,
                5.0 + se * span_mid,
                side * (19.5 + ce * span_mid),
            );
            let spread_tip = Vec3::new(
                -6.2 + stroke_sweep_x,
                spread_elbow.y + st * span_outer,
                spread_elbow.z + side * (ct * span_outer),
            );

            let sh_l = fold_shoulder.lerp(spread_shoulder, wing_spread);
            let el_l = fold_elbow.lerp(spread_elbow, wing_spread);
            let tp_l = fold_tip.lerp(spread_tip, wing_spread);

            // 4 fanned primary feather tips trailing elastically behind the wrist!
            let mut primaries = [Vec3::default(); 4];
            for (i, prim) in primaries.iter_mut().enumerate() {
                let f = i as f32 / 3.0; // 0 = leading outer tip, 3 = inner trailing feather
                let p_lag = (wing_theta - (0.78 + f * 0.24)).sin() * 0.96 + 0.05;
                let (sp_l, cp_l) = p_lag.sin_cos();
                let p_outer = lerp(span_outer + 4.2, 5.5, f);
                let p_x = lerp(-2.2, -17.6, f) + stroke_sweep_x * (1.0 - f * 0.65);
                let spread_p = Vec3::new(
                    p_x,
                    spread_elbow.y + sp_l * p_outer - f * 2.0,
                    spread_elbow.z + side * (cp_l * p_outer),
                );
                let fold_p = fold_elbow.lerp(fold_tip, 0.4 + f * 0.6);
                *prim = body_to_world(fold_p.lerp(spread_p, wing_spread));
            }

            WingPose {
                side,
                shoulder: body_to_world(sh_l),
                elbow: body_to_world(el_l),
                tip: body_to_world(tp_l),
                primaries,
                spread: wing_spread,
                flap_angle,
            }
        };
        let wings = [build_wing(-1.0), build_wing(1.0)];

        // Dainty orange-ochre stick legs with tiny forked toes
        // Completely tucked away during mochi puff-ball sleep AND ball roll!
        // Neatly tucked beneath belly during mid-air hop & wing-flap glide!
        let hide_feet = (puff * 1.25).max(roll_tuck * 1.35).clamp(0.0, 1.0);
        let feet_vis = (1.0 - smoothstep(0.18, 0.78, hide_feet)).clamp(0.0, 1.0);
        let air_tuck = (hop_tuck * hop_b).max(flap_b).clamp(0.0, 1.0);

        let build_foot = |side: f32| -> FootPose {
            let hip_world = body_to_world(Vec3::new(-0.5, -24.0, side * 5.8));

            // Grounded foot target (ultra-short delicate black stick feet clearly peeking right beneath the plump orb!)
            let ground_foot = Vec3::new(1.5, 0.0, side * 6.8).rotate_y(self.yaw);
            let ground_ankle = Vec3::new(-0.2, 6.2, side * 6.4).rotate_y(self.yaw);

            // Air-tucked foot target (both tiny black feet neatly tucked beneath the round belly!)
            let tucked_foot = body_to_world(Vec3::new(
                lerp(0.0, -4.8, flap_b),
                lerp(-30.5, -27.8, flap_b),
                side * 5.2,
            ));
            let tucked_ankle = body_to_world(Vec3::new(
                lerp(-1.5, -5.6, flap_b),
                -25.2,
                side * 5.4,
            ));

            // Sleep-retracted position inside the belly
            let hidden_pos = body_to_world(Vec3::new(0.0, -12.0, side * 4.2));

            let mut foot = ground_foot.lerp(tucked_foot, air_tuck);
            let mut ankle = ground_ankle.lerp(tucked_ankle, air_tuck);

            if chirp_hop > 0.5 || load_bob > 0.5 {
                let lift = (chirp_hop + load_bob) * 0.72;
                foot.y += lift;
                ankle.y += lift * 0.85;
            }

            // Pull inside belly as feet retract for mochi sleep / ball roll
            foot = foot.lerp(hidden_pos, hide_feet);
            ankle = ankle.lerp(hidden_pos, hide_feet);

            // Ultra-tiny cute 3-toe stick feet + tiny rear hallux
            let toe_scale = (1.0 - air_tuck * 0.35) * feet_vis;
            let toe_drop = -air_tuck * 1.4;
            let toe_local = [
                Vec3::new(4.4 * toe_scale, toe_drop, -2.7 * toe_scale),
                Vec3::new(5.2 * toe_scale, toe_drop, 0.0),
                Vec3::new(4.4 * toe_scale, toe_drop, 2.7 * toe_scale),
                Vec3::new(-2.4 * toe_scale, toe_drop * 0.5, 0.0),
            ];
            let mut toes = [Vec3::default(); 4];
            for i in 0..4 {
                toes[i] = foot.add(toe_local[i].rotate_y(self.yaw));
            }

            let contact = if feet_vis > 0.5 && foot.y < 3.5 {
                (1.0 - foot.y / 3.5).clamp(0.0, 1.0) * feet_vis
            } else {
                0.0
            };

            FootPose {
                hip: hip_world,
                ankle,
                foot,
                toes,
                visibility: feet_vis,
                contact,
            }
        };
        let feet = [build_foot(-1.0), build_foot(1.0)];

        // Eye expression mode
        let eye_mode = if puff > 0.58 {
            SparrowEyeMode::Sleep
        } else if chirp_env > 0.15 {
            SparrowEyeMode::Happy
        } else if self.blink_timer > 0.0 {
            SparrowEyeMode::Blink
        } else if peck_strike > 0.35 || roll_tuck > 0.35 {
            SparrowEyeMode::Focused
        } else {
            SparrowEyeMode::Open
        };

        // Subtle pupil/catchlight gaze toward cursor
        let to_cursor = self.cursor.sub(self.pos);
        let eye_look = if to_cursor.len() > 8.0 && puff < 0.3 {
            let d = to_cursor.normalized();
            Vec2::new(d.x * 0.5, d.y * 0.4)
        } else {
            Vec2::default()
        };

        // FX channels
        let fx_zzz = smoothstep(0.62, 0.96, puff);
        let fx_wing_arcs = smoothstep(0.35, 0.92, flap_b);
        let fx_peck_spark = if self.peck_spark_timer > 0.01 {
            let alpha = (self.peck_spark_timer / 0.24).clamp(0.0, 1.0);
            // Anchor spark right near the ground in front of the pecking beak!
            let impact_dir = Vec3::new(1.0, 0.0, 0.0).rotate_y(self.yaw);
            let spark_pos = Vec3::new(impact_dir.x * 24.0, 2.2, impact_dir.z * 24.0);
            Some((spark_pos, alpha, self.peck_spark_seed))
        } else {
            None
        };

        // Dynamic ground shadow softens & shrinks gracefully with airborne height, and deepens softly
        // when the squishy mochi puff-ball rests flush on the ground!
        let shadow_fade = ((1.0 - airborne_y * 0.014).clamp(0.56, 1.0)) * lerp(1.0, 1.08, puff);

        SparrowPose {
            variant: self.variant,
            body_center,
            rump_pos,
            rump_r,
            chest_pos,
            chest_r,
            head_pos,
            head_rx,
            head_ry,
            body_yaw: self.yaw,
            body_pitch,
            body_roll,
            head_yaw_rel,
            head_pitch_rel,
            head_roll_rel,
            squash,
            puff_blend: puff,
            roll_blend: roll_tuck,
            airborne_y,
            beak_base,
            beak_upper_tip,
            beak_lower_tip,
            beak_open,
            tail_base,
            tail_mid,
            tail_tips,
            wings,
            feet,
            eye_mode,
            eye_look,
            fx_phase: self.time,
            fx_zzz,
            fx_wing_arcs,
            fx_peck_spark,
            fx_roll_lines: roll_lines,
            fx_roll_dir: roll_dir,
            fx_chirp,
            fx_loading: load_b,
            shadow_fade,
        }
    }
}
