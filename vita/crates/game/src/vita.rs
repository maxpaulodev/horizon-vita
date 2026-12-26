//! The console: buttons and sticks, clocks, vitaGL, files and the log.
use crate::app::App;
use std::ffi::{CString, c_char, c_int};
use std::io::Write;
use vitasdk_sys::*;
// Links the C functions Rust's standard library expects and the console lacks.
use vita_newlib_shims as _;

/// 128 MiB for Rust: eight chunks of blocks and what the workers build. vitaGL takes most of the rest.
#[used]
#[unsafe(export_name = "_newlib_heap_size_user")]
pub static HEAP: u32 = 128 << 20;
#[used]
#[unsafe(export_name = "sceUserMainThreadStackSize")]
pub static STACK: u32 = 1 << 20;

const DATA: &str = "ux0:data/HorizonVita";

#[derive(Clone, Copy, Debug, Default)]
pub struct Pad {
    pub walk: [f32; 2],
    pub look: [f32; 2],
    pub cross: bool,
    pub circle: bool,
    pub square: bool,
    pub triangle: bool,
    pub l: bool,
    pub r: bool,
    pub up: bool,
    pub down: bool,
    pub right: bool,
    pub start: bool,
    pub select: bool,
}

unsafe extern "C" {
    fn vglInitExtended(pool: c_int, w: c_int, h: c_int, ram_threshold: c_int, msaa: c_int) -> u8;
    fn vglSwapBuffers(dialog: u8);
    fn vglWaitVblankStart(on: u8);
    fn shark_init(path: *const c_char) -> c_int;
}

pub fn log(text: &str) {
    println!("{text}");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{DATA}/log.txt")) {
        let _ = writeln!(f, "{text}");
    }
}
/// Your own world if there is one, otherwise the demo that comes with the game.
pub fn world() -> Option<String> {
    [format!("{DATA}/world.hvw"), "app0:world.hvw".into()].into_iter().find(|p| std::fs::File::open(p).is_ok())
}
pub fn save(name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let path = format!("{DATA}/{name}");
    std::fs::write(&path, bytes)?;
    Ok(path)
}
pub fn vsync(on: bool) {
    unsafe { vglWaitVblankStart(on as u8) };
}
/// The game runs on the first core, the two workers on the others.
pub fn pin_worker(i: usize) {
    unsafe {
        let mask = [SCE_KERNEL_CPU_MASK_USER_1, SCE_KERNEL_CPU_MASK_USER_2][i & 1];
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), mask as c_int);
    }
}

fn read_pad() -> Pad {
    let mut c: SceCtrlData = unsafe { std::mem::zeroed() };
    unsafe { sceCtrlPeekBufferPositive(0, &mut c, 1) };
    let on = |b: u32| c.buttons & b != 0;
    // The sticks rest anywhere near the middle.
    let axis = |v: u8| {
        let v = (v as f32 - 127.5) / 127.5;
        if v.abs() < 0.18 { 0.0 } else { (v.abs() - 0.18) / 0.82 * v.signum() }
    };
    Pad {
        walk: [axis(c.lx), axis(c.ly)],
        look: [axis(c.rx), axis(c.ry)],
        cross: on(SCE_CTRL_CROSS),
        circle: on(SCE_CTRL_CIRCLE),
        square: on(SCE_CTRL_SQUARE),
        triangle: on(SCE_CTRL_TRIANGLE),
        l: on(SCE_CTRL_LTRIGGER),
        r: on(SCE_CTRL_RTRIGGER),
        up: on(SCE_CTRL_UP),
        down: on(SCE_CTRL_DOWN),
        right: on(SCE_CTRL_RIGHT),
        start: on(SCE_CTRL_START),
        select: on(SCE_CTRL_SELECT),
    }
}

/// Shows a message in the system's own window, which needs no shaders, and waits for it to be closed.
fn message(text: &str) {
    log(text);
    let text = CString::new(text.replace('\0', " ")).unwrap();
    unsafe {
        let mut user: SceMsgDialogUserMessageParam = std::mem::zeroed();
        user.buttonType = SCE_MSG_DIALOG_BUTTON_TYPE_OK as _;
        user.msg = text.as_ptr().cast();
        let mut p: SceMsgDialogParam = std::mem::zeroed();
        // What the header's inline sceMsgDialogParamInit does.
        let common = &raw mut p.commonParam;
        (*common).magic = (SCE_COMMON_DIALOG_MAGIC_NUMBER as u32).wrapping_add(common as u32);
        p.sdkVersion = 0x0357_0011;
        p.mode = SCE_MSG_DIALOG_MODE_USER_MSG as _;
        p.userMsgParam = &mut user;
        if sceMsgDialogInit(&p) < 0 {
            return;
        }
        while sceMsgDialogGetStatus() == SCE_COMMON_DIALOG_STATUS_RUNNING as _ {
            crate::gl::glClearColor(0.06, 0.08, 0.12, 1.0);
            crate::gl::glClear(crate::gl::COLOR_AND_DEPTH);
            vglSwapBuffers(1);
        }
        sceMsgDialogTerm();
    }
}

pub fn run() {
    let _ = std::fs::create_dir_all(DATA);
    let _ = std::fs::write(format!("{DATA}/log.txt"), concat!("Horizon Vita ", env!("CARGO_PKG_VERSION"), "\n"));
    std::panic::set_hook(Box::new(|info| log(&format!("{info}"))));
    unsafe {
        sceCtrlSetSamplingMode(SCE_CTRL_MODE_ANALOG_WIDE);
        scePowerSetArmClockFrequency(444);
        scePowerSetBusClockFrequency(222);
        scePowerSetGpuClockFrequency(222);
        scePowerSetGpuXbarClockFrequency(166);
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), SCE_KERNEL_CPU_MASK_USER_0 as c_int);
        vglInitExtended(0, 960, 544, 12 << 20, 0);
        // vitaGL has looked in ur0: by now; some consoles keep the compiler here.
        if shark_init(c"ux0:data/libshacccg.suprx".as_ptr()) < 0 {
            message("libshacccg.suprx was not found.\n\nInstall it with the ShaRKBR33D app, then start Horizon Vita again.");
            return;
        }
        vglWaitVblankStart(1);
    }
    // Each stage is logged, so that a crash says how far the start got.
    log("start: vitaGL and the shader compiler");
    let mut app = match App::new() {
        Ok(a) => a,
        Err(e) => return message(&format!("Horizon Vita could not start.\n\n{e}")),
    };
    let now = || unsafe { sceKernelGetProcessTimeWide() };
    let (mut last, mut cpu, mut awake) = (now(), 0.0, 0);
    loop {
        let start = now();
        let dt = (start - last) as f32 * 1e-6;
        last = start;
        app.frame(&read_pad(), dt, cpu);
        cpu = (now() - start) as f32 * 1e-6;
        unsafe {
            vglSwapBuffers(0);
            awake += 1;
            if awake == 1 {
                log("start: first frame shown");
            }
            if awake % 600 == 0 {
                sceKernelPowerTick(SCE_KERNEL_POWER_TICK_DISABLE_AUTO_SUSPEND);
            }
        }
    }
}
