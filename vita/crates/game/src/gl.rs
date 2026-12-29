//! The part of OpenGL ES 2 the client draws with: vitaGL on the console, the system's GLES in the PC preview.
#![allow(non_snake_case)]
use std::ffi::{CStr, CString, c_char, c_void};

/// vitaGL sizes buffers with an `int`; the standard uses a pointer-sized one.
#[cfg(target_os = "vita")]
pub type Size = i32;
#[cfg(not(target_os = "vita"))]
pub type Size = isize;

pub const TRIANGLES: u32 = 4;
pub const LESS: u32 = 0x201;
pub const LEQUAL: u32 = 0x203;
pub const SRC_ALPHA: u32 = 0x302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x303;
pub const CULL_FACE: u32 = 0xb44;
pub const DEPTH_TEST: u32 = 0xb71;
pub const BLEND: u32 = 0xbe2;
pub const TEXTURE_2D: u32 = 0xde1;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const SHORT: u32 = 0x1402;
pub const UNSIGNED_SHORT: u32 = 0x1403;
pub const FLOAT: u32 = 0x1406;
pub const RGBA: u32 = 0x1908;
pub const NEAREST: i32 = 0x2600;
pub const LINEAR_MIPMAP_NEAREST: i32 = 0x2701;
pub const MAG_FILTER: u32 = 0x2800;
pub const MIN_FILTER: u32 = 0x2801;
pub const WRAP_S: u32 = 0x2802;
pub const WRAP_T: u32 = 0x2803;
pub const CLAMP_TO_EDGE: i32 = 0x812f;
pub const COLOR_AND_DEPTH: u32 = 0x4100;
pub const ARRAY_BUFFER: u32 = 0x8892;
pub const ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
pub const STREAM_DRAW: u32 = 0x88e0;
pub const STATIC_DRAW: u32 = 0x88e4;
// vitaGL takes the standard names to mean GLSL and rewrites the text; its own names are for Cg, left as written.
#[cfg(target_os = "vita")]
const VERTEX_SHADER: u32 = 0x890e;
#[cfg(target_os = "vita")]
const FRAGMENT_SHADER: u32 = 0x890f;
#[cfg(not(target_os = "vita"))]
const VERTEX_SHADER: u32 = 0x8b31;
#[cfg(not(target_os = "vita"))]
const FRAGMENT_SHADER: u32 = 0x8b30;
const COMPILE_STATUS: u32 = 0x8b81;
const LINK_STATUS: u32 = 0x8b82;

#[cfg_attr(not(target_os = "vita"), link(name = "GLESv2"))]
unsafe extern "C" {
    pub fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub fn glClear(mask: u32);
    pub fn glEnable(cap: u32);
    pub fn glDisable(cap: u32);
    pub fn glBlendFunc(s: u32, d: u32);
    pub fn glDepthMask(on: u8);
    pub fn glColorMask(red: u8, green: u8, blue: u8, alpha: u8);
    pub fn glDepthFunc(func: u32);
    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(s: u32, n: i32, text: *const *const c_char, len: *const i32);
    fn glCompileShader(s: u32);
    fn glGetShaderiv(s: u32, what: u32, out: *mut i32);
    fn glGetShaderInfoLog(s: u32, max: i32, len: *mut i32, out: *mut c_char);
    fn glCreateProgram() -> u32;
    fn glAttachShader(p: u32, s: u32);
    fn glBindAttribLocation(p: u32, i: u32, name: *const c_char);
    fn glLinkProgram(p: u32);
    fn glGetProgramiv(p: u32, what: u32, out: *mut i32);
    pub fn glUseProgram(p: u32);
    fn glGetUniformLocation(p: u32, name: *const c_char) -> i32;
    pub fn glUniform1f(at: i32, x: f32);
    pub fn glUniform2f(at: i32, x: f32, y: f32);
    pub fn glUniform3f(at: i32, x: f32, y: f32, z: f32);
    pub fn glUniformMatrix4fv(at: i32, n: i32, transpose: u8, m: *const f32);
    pub fn glGenBuffers(n: i32, out: *mut u32);
    pub fn glDeleteBuffers(n: i32, ids: *const u32);
    pub fn glBindBuffer(target: u32, id: u32);
    pub fn glBufferData(target: u32, size: Size, data: *const c_void, usage: u32);
    pub fn glEnableVertexAttribArray(i: u32);
    pub fn glDisableVertexAttribArray(i: u32);
    pub fn glVertexAttribPointer(i: u32, n: i32, kind: u32, normalized: u8, stride: i32, at: *const c_void);
    pub fn glDrawElements(mode: u32, n: i32, kind: u32, at: *const c_void);
    pub fn glGenTextures(n: i32, out: *mut u32);
    pub fn glBindTexture(target: u32, id: u32);
    pub fn glTexParameteri(target: u32, what: u32, v: i32);
    fn glTexImage2D(target: u32, level: i32, inner: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, data: *const c_void);
    #[cfg(target_os = "vita")]
    #[cfg(target_os = "vita")]
    fn vglGetTexDataPointer(target: u32) -> *mut c_void;
    fn glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *const c_void);
    #[cfg(not(target_os = "vita"))]
    pub fn glFinish();
    #[cfg(not(target_os = "vita"))]
    pub fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, out: *mut c_void);
}

pub struct Program(pub u32);
impl Program {
    /// `attributes[i]` is bound to index `i`.
    pub fn new(name: &str, vertex: &str, fragment: &str, attributes: &[&CStr]) -> Result<Self, String> {
        unsafe {
            let p = glCreateProgram();
            for (stage, kind, source) in [("vertex", VERTEX_SHADER, vertex), ("fragment", FRAGMENT_SHADER, fragment)] {
                let s = glCreateShader(kind);
                let text = CString::new(source).unwrap();
                glShaderSource(s, 1, &text.as_ptr(), std::ptr::null());
                glCompileShader(s);
                let mut ok = 0;
                glGetShaderiv(s, COMPILE_STATUS, &mut ok);
                if ok == 0 {
                    let mut log = vec![0u8; 2048];
                    glGetShaderInfoLog(s, 2047, std::ptr::null_mut(), log.as_mut_ptr().cast());
                    let text = CStr::from_bytes_until_nul(&log).map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
                    return Err(format!("{name} {stage} shader failed to compile: {text}"));
                }
                glAttachShader(p, s);
            }
            for (i, a) in attributes.iter().enumerate() {
                glBindAttribLocation(p, i as u32, a.as_ptr());
            }
            glLinkProgram(p);
            let mut ok = 0;
            glGetProgramiv(p, LINK_STATUS, &mut ok);
            crate::platform::log(&format!("start: {name} shaders"));
            if ok == 0 { Err(format!("{name} shaders failed to link")) } else { Ok(Self(p)) }
        }
    }
    pub fn uniform(&self, name: &CStr) -> i32 {
        unsafe { glGetUniformLocation(self.0, name.as_ptr()) }
    }
}

/// Uploads square RGBA levels, largest first.
pub fn texture(levels: &[Vec<u8>], [wide, high]: [usize; 2], min: i32) -> u32 {
    let mut id = 0;
    unsafe {
        glGenTextures(1, &mut id);
        glBindTexture(TEXTURE_2D, id);
        glTexParameteri(TEXTURE_2D, MIN_FILTER, min);
        glTexParameteri(TEXTURE_2D, MAG_FILTER, NEAREST);
        glTexParameteri(TEXTURE_2D, WRAP_S, CLAMP_TO_EDGE);
        glTexParameteri(TEXTURE_2D, WRAP_T, CLAMP_TO_EDGE);
        for (i, px) in levels.iter().enumerate() {
            let (level, w, h, data) = (i as i32, (wide >> i) as i32, (high >> i) as i32, px.as_ptr().cast());
            // vitaGL makes room for a further level only through glTexSubImage2D.
            #[cfg(target_os = "vita")]
            if level > 0 {
                glTexSubImage2D(TEXTURE_2D, level, 0, 0, w, h, RGBA, UNSIGNED_BYTE, data);
                continue;
            }
            glTexImage2D(TEXTURE_2D, level, RGBA as i32, w, h, 0, RGBA, UNSIGNED_BYTE, data);
        }
    }
    id
}

/// Puts a square of pixels into one level of a texture whose first is `wide` across.
pub fn patch(id: u32, wide: usize, level: usize, [x, y]: [usize; 2], side: usize, px: &[u8]) {
    unsafe {
        glBindTexture(TEXTURE_2D, id);
        #[cfg(not(target_os = "vita"))]
        {
            let _ = wide;
            glTexSubImage2D(TEXTURE_2D, level as i32, x as i32, y as i32, side as i32, side as i32, RGBA, UNSIGNED_BYTE, px.as_ptr().cast());
        }
        // vitaGL would copy the whole texture first, since the GPU may be at it. Its pixels lie row by row, the levels
        // one behind the other; at worst a frame shows half of the old picture and half of the new.
        #[cfg(target_os = "vita")]
        {
            let data = vglGetTexDataPointer(TEXTURE_2D).cast::<u8>();
            if data.is_null() {
                return;
            }
            let start: usize = (0..level).map(|l| (wide >> l) * (wide >> l) * 4).sum();
            for row in 0..side {
                std::ptr::copy_nonoverlapping(px.as_ptr().add(row * side * 4), data.add(start + ((y + row) * (wide >> level) + x) * 4), side * 4);
            }
        }
    }
}

pub fn buffer<T: Copy>(target: u32, data: &[T], usage: u32) -> u32 {
    let mut id = 0;
    unsafe {
        glGenBuffers(1, &mut id);
        glBindBuffer(target, id);
        glBufferData(target, size_of_val(data) as Size, data.as_ptr().cast(), usage);
    }
    id
}
