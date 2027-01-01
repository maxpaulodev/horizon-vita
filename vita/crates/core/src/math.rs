//! The few vector operations the client needs. Matrices are column-major, as OpenGL takes them.
pub type Vec3 = [f32; 3];
pub type Mat4 = [f32; 16];

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

/// `fov_y` in radians.
pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y * 0.5).tan();
    let mut m = [0.0; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = (far + near) / (near - far);
    m[11] = -1.0;
    m[14] = 2.0 * far * near / (near - far);
    m
}

/// Where a camera looks: Minecraft's angles, yaw 0 = +z, pitch positive = down, radians.
pub fn forward(yaw: f32, pitch: f32) -> Vec3 {
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The rotation part of the view; positions are made camera-relative before it.
pub fn view(yaw: f32, pitch: f32) -> Mat4 {
    let f = forward(yaw, pitch);
    let r = [-yaw.cos(), 0.0, -yaw.sin()];
    let u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    [r[0], u[0], -f[0], 0.0, r[1], u[1], -f[1], 0.0, r[2], u[2], -f[2], 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// A move, turns by degrees and a size as matrices, for poses given as a chain of them.
pub fn moved(v: Vec3) -> Mat4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, v[0], v[1], v[2], 1.0]
}
pub fn sized(v: Vec3) -> Mat4 {
    [v[0], 0.0, 0.0, 0.0, 0.0, v[1], 0.0, 0.0, 0.0, 0.0, v[2], 0.0, 0.0, 0.0, 0.0, 1.0]
}
/// Counter-clockwise about the x, y or z axis (0, 1, 2).
pub fn turned(axis: usize, degrees: f32) -> Mat4 {
    let (s, c) = degrees.to_radians().sin_cos();
    let mut m = moved([0.0; 3]);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    (m[a * 4 + a], m[a * 4 + b], m[b * 4 + a], m[b * 4 + b]) = (c, s, -s, c);
    m
}
/// About an axis one long.
pub fn about([x, y, z]: Vec3, radians: f32) -> Mat4 {
    let (s, c) = radians.sin_cos();
    let d = 1.0 - c;
    [x * x * d + c, y * x * d + z * s, z * x * d - y * s, 0.0, x * y * d - z * s, y * y * d + c, z * y * d + x * s, 0.0, x * z * d + y * s, y * z * d - x * s, z * z * d + c, 0.0, 0.0, 0.0, 0.0, 1.0]
}
/// The product of a chain, applied from the last to the first.
pub fn chain(all: &[Mat4]) -> Mat4 {
    all.iter().fold(moved([0.0; 3]), |a, b| mul(&a, b))
}
