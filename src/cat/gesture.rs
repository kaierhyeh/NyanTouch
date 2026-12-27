use std::collections::VecDeque;

use crate::math::Vec2;

/// Detects deliberate gentle back-and-forth petting (`Purr`) vs. vigorous hard shaking (`Dizzy`).
pub(super) struct GestureDetector {
    last_pos: Vec2,
    stroke_start: Vec2,
    stroke_len: f32,
    stroke_dir: Vec2,
    reversals: VecDeque<(f32, f32, f32)>, // (timestamp, length, speed)
    cooldown_until: f32,
    initialized: bool,
}

impl GestureDetector {
    pub(super) fn new() -> Self {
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
    pub(super) fn feed(&mut self, pos: Vec2, now: f32, cat_pos: Vec2) -> Option<bool> {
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

        // Gentle shake / petting -> Purr:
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
