use std::f32::consts::PI;

/// 22-degree isometric elevation angle (in radians) for 2.5D projection.
pub const ELEVATION_RAD: f32 = 22.0 * PI / 180.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn normalized(self) -> Self {
        let l = self.len();
        if l > 1e-5 {
            self.scale(1.0 / l)
        } else {
            Self::new(1.0, 0.0)
        }
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(lerp(self.x, o.x, t), lerp(self.y, o.y, t))
    }
}

/// 3D point in cat/world space:
/// - x: right on screen
/// - y: height above ground (up is positive)
/// - z: depth toward viewer (down on screen is positive)
#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn normalized(self) -> Self {
        let l = self.len();
        if l > 1e-5 {
            self.scale(1.0 / l)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }

    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(lerp(self.x, o.x, t), lerp(self.y, o.y, t), lerp(self.z, o.z, t))
    }

    /// Rotate around Y axis by `yaw` (radians).
    /// yaw = 0 faces +X; yaw = PI/2 faces +Z (down on screen).
    pub fn rotate_y(self, yaw: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        Self::new(self.x * c - self.z * s, self.y, self.x * s + self.z * c)
    }

    /// Rotate around Z axis (pitch forward/backward in local +X facing frame).
    pub fn rotate_z(self, pitch: f32) -> Self {
        let (s, c) = pitch.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c, self.z)
    }

    /// Rotate around X axis (roll sideways in local +X facing frame).
    pub fn rotate_x(self, roll: f32) -> Self {
        let (s, c) = roll.sin_cos();
        Self::new(self.x, self.y * c - self.z * s, self.y * s + self.z * c)
    }
}

/// Projected 2D screen point with depth for painter's-algorithm sorting.
#[derive(Clone, Copy, Debug, Default)]
pub struct Projected {
    pub x: f32,
    pub y: f32,
    pub depth: f32,
}

/// Orthographic projection at 22° elevation.
pub fn project(p: Vec3, origin: Vec2, scale: f32) -> Projected {
    let sin_e = ELEVATION_RAD.sin();
    let cos_e = ELEVATION_RAD.cos();
    Projected {
        x: origin.x + p.x * scale,
        y: origin.y + (p.z * sin_e - p.y * cos_e) * scale,
        depth: p.z * cos_e + p.y * sin_e,
    }
}

/// Analytic 2-bone IK solver in 3D space.
/// Returns the knee/elbow joint position given `root`, `target`, bone lengths `l1`, `l2`,
/// and a `bend_dir` hint vector indicating which way the joint should bend.
pub fn solve_two_bone_ik(root: Vec3, target: Vec3, l1: f32, l2: f32, bend_dir: Vec3) -> Vec3 {
    let diff = target.sub(root);
    let max_reach = (l1 + l2 - 0.05).max(0.1);
    let min_reach = (l1 - l2).abs() + 0.05;
    let dist = diff.len().clamp(min_reach, max_reach);
    let dir = diff.normalized();

    // Law of cosines for angle at root
    let cos_a = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    // Orthogonalize bend_dir against dir
    let mut ortho = bend_dir.sub(dir.scale(bend_dir.dot(dir)));
    if ortho.len() < 1e-4 {
        ortho = Vec3::new(0.0, 1.0, 0.0).sub(dir.scale(dir.y));
    }
    let ortho = ortho.normalized();

    root.add(dir.scale(l1 * cos_a)).add(ortho.scale(l1 * sin_a))
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Wrap angle into [-PI, PI] in O(1) time (safe against non-finite values).
#[inline]
pub fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    (a + PI).rem_euclid(2.0 * PI) - PI
}

/// Exponential smoothing factor for frame-rate independent damping.
#[inline]
pub fn exp_alpha(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// Critically damped 1D spring step.
pub fn damp_spring(val: &mut f32, vel: &mut f32, target: f32, omega: f32, dt: f32) {
    let f = 1.0 + 2.0 * dt * omega;
    let oo = omega * omega;
    let dt_oo = dt * oo;
    let dt2_oo = dt * dt_oo;
    let inv_det = 1.0 / (f + dt2_oo);
    let new_val = (f * *val + dt * *vel + dt2_oo * target) * inv_det;
    let new_vel = (*vel + dt_oo * (target - *val)) * inv_det;
    *val = new_val;
    *vel = new_vel;
}

/// Critically damped angular spring step (shortest path across +-PI).
pub fn damp_angle(angle: &mut f32, vel: &mut f32, target: f32, omega: f32, dt: f32) {
    let diff = wrap_angle(target - *angle);
    let mut unwrapped = *angle;
    damp_spring(&mut unwrapped, vel, *angle + diff, omega, dt);
    *angle = wrap_angle(unwrapped);
}
