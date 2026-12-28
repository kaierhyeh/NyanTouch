use std::collections::VecDeque;

use crate::math::Vec2;

/// Self-contained rapid back-and-forth mouse shake detector for the Red Panda.
/// Triggers the classic startled "Standing Threat Pose" when the cursor is shaken briskly.
pub(super) struct ShakeDetector {
    last_pos: Vec2,
    stroke_start: Vec2,
    stroke_len: f32,
    stroke_dir: Vec2,
    reversals: VecDeque<(f32, f32, f32)>, // (timestamp, stroke_length, speed)
    cooldown_until: f32,
    initialized: bool,
}

impl ShakeDetector {
    pub(super) fn new() -> Self {
        Self {
            last_pos: Vec2::default(),
            stroke_start: Vec2::default(),
            stroke_len: 0.0,
            stroke_dir: Vec2::new(1.0, 0.0),
            reversals: VecDeque::with_capacity(24),
            cooldown_until: 0.0,
            initialized: false,
        }
    }

    /// Feeds a new cursor position at timestamp `now`.
    /// Returns `true` when a brisk back-and-forth shake gesture is detected.
    pub(super) fn feed(&mut self, pos: Vec2, now: f32) -> bool {
        if !self.initialized {
            self.last_pos = pos;
            self.stroke_start = pos;
            self.initialized = true;
            return false;
        }

        let delta = pos.sub(self.last_pos);
        let step = delta.len();
        self.last_pos = pos;
        if step < 2.0 {
            return false;
        }

        let dir = delta.scale(1.0 / step);
        self.stroke_len += step;

        let dot = dir.x * self.stroke_dir.x + dir.y * self.stroke_dir.y;
        if dot < -0.35 && self.stroke_len > 14.0 {
            let dt = self
                .reversals
                .back()
                .map(|(t, _, _)| (now - *t).max(0.016))
                .unwrap_or(0.10);
            let seg_len = pos.sub(self.stroke_start).len();
            let speed = seg_len / dt;

            self.reversals.push_back((now, seg_len, speed));
            while self.reversals.len() > 24 {
                self.reversals.pop_front();
            }

            self.stroke_start = pos;
            self.stroke_len = 0.0;
            self.stroke_dir = dir;
        } else if self.stroke_len <= 14.0 {
            self.stroke_dir = dir;
        }

        while let Some(&(t, _, _)) = self.reversals.front() {
            if now - t > 1.3 {
                self.reversals.pop_front();
            } else {
                break;
            }
        }

        if now < self.cooldown_until {
            return false;
        }

        // >= 4 brisk back-and-forth reversals within 1.1s
        let shake_strokes: Vec<&(f32, f32, f32)> = self
            .reversals
            .iter()
            .filter(|&&(t, len, spd)| now - t <= 1.1 && len >= 30.0 && spd >= 380.0)
            .collect();

        if shake_strokes.len() >= 4 {
            let avg_spd =
                shake_strokes.iter().map(|s| s.2).sum::<f32>() / shake_strokes.len() as f32;
            if avg_spd >= 460.0 {
                self.reversals.clear();
                self.cooldown_until = now + 2.8;
                return true;
            }
        }

        false
    }
}
