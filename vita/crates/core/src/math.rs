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
