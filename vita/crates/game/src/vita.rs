//! The console: buttons and sticks, clocks, vitaGL, files and the log.
use crate::app::App;
use crate::pace::Pace;
use horizon_vita_core::sound::{Mixer, OUT};
use std::ffi::{CString, c_char, c_int};
use std::io::Write;
use std::sync::{Arc, Mutex};
use vitasdk_sys::*;
// Links the C functions Rust's standard library expects and the console lacks.
use vita_newlib_shims as _;

/// 256 MiB for Rust. At eight chunks with two spare rings in new land up to 175 MB are in use, and what was given back
/// lies in pieces between: of 224 MiB there were 40 MB free once and no 600 KB of them together. vitaGL takes most of the
/// rest, which is enough because the package asks for the larger share a game can have (`ATTRIBUTE2`).
#[used]
#[unsafe(export_name = "_newlib_heap_size_user")]
pub static HEAP: u32 = 256 << 20;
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
    pub left: bool,
    pub right: bool,
    pub start: bool,
    pub select: bool,
    /// Where a finger is on the screen.
    pub touch: Option<[f32; 2]>,
}

unsafe extern "C" {
    fn vglSetParamBufferSize(size: u32);
    fn vglInitExtended(pool: c_int, w: c_int, h: c_int, ram_threshold: c_int, msaa: c_int) -> u8;
    fn vglSwapBuffers(dialog: u8);
    fn eglSwapInterval(display: *const c_char, interval: c_int) -> u8;
    fn shark_init(path: *const c_char) -> c_int;
    fn sceAppMgrLoadExec(path: *const c_char, argv: *const *const c_char, options: *const std::ffi::c_void) -> c_int;
    fn vglMemFree(kind: c_int) -> usize;
    fn vglMemTotal(kind: c_int) -> usize;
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
/// The looks prepared from the player's own game, if they are there.
pub fn pack() -> Option<String> {
    Some(format!("{DATA}/game.hvp")).filter(|p| std::fs::File::open(p).is_ok())
}
pub fn folder() -> String {
    DATA.into()
}
/// Plays the mixer on a thread of its own. Without sound the game goes on.
pub fn sound(mixer: Arc<Mutex<Mixer>>) {
    const GRAIN: usize = 512;
    let play = move || unsafe {
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), SCE_KERNEL_CPU_MASK_USER_2 as c_int);
        let port = sceAudioOutOpenPort(SCE_AUDIO_OUT_PORT_TYPE_BGM as _, GRAIN as _, OUT as _, SCE_AUDIO_OUT_MODE_STEREO as _);
        if port < 0 {
            return log(&format!("no sound: {port:#x}"));
        }
        // Ahead of the workers, which fill whole cores.
        sceKernelChangeThreadPriority(sceKernelGetThreadId(), 96);
        // One plays while the other is filled.
        let mut buffers = [[0i16; GRAIN * 2]; 2];
        let mut turn = 0;
        loop {
            mixer.lock().unwrap().mix(&mut buffers[turn]);
            sceAudioOutOutput(port, buffers[turn].as_ptr().cast());
            turn ^= 1;
        }
    };
    if let Err(e) = std::thread::Builder::new().name("sound".into()).stack_size(128 << 10).spawn(play) {
        log(&format!("no sound: {e}"));
    }
}
pub fn save(name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let path = format!("{DATA}/{name}");
    std::fs::write(&path, bytes)?;
    Ok(path)
}
/// Waits until the next frame is due, at so many a second.
fn hold(pace: &mut Pace, last: &mut u8, rate: u8) {
    // How many times the screen shows one frame, at the least.
    let shown = match rate {
        0 => 0,
        20 => 3,
        30 => 2,
        _ => 1,
    };
    unsafe {
        if *last != rate {
            (*last, *pace) = (rate, Pace::default());
            eglSwapInterval(std::ptr::null(), shown);
        }
        match rate {
            // By the screen's own beat, so that each frame shows equally long. Waiting here rather than for the queue
            // of finished frames keeps the buttons quick.
            20 | 30 => (0..pace.wait(sceDisplayGetVcount() as u64, shown as u64, 0)).for_each(|_| _ = sceDisplayWaitVblankStart()),
            // The screen's sixty are no multiple of these: some frames show twice, others once.
            40..60 => {
                let step = 1_000_000 / rate as u64;
                let left = pace.wait(sceKernelGetProcessTimeWide(), step, step);
                if left > 0 {
                    sceKernelDelayThread(left as u32);
                }
            }
            _ => {}
        }
    }
}
/// The game runs on the first core, the two workers on the others.
pub fn pin_worker(i: usize) {
    unsafe {
        let mask = [SCE_KERNEL_CPU_MASK_USER_1, SCE_KERNEL_CPU_MASK_USER_2][i & 1];
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), mask as c_int);
        // What threads get unless told otherwise; lower goes first.
        sceKernelChangeThreadPriority(sceKernelGetThreadId(), 160);
    }
}
/// The card is as slow as it is.
pub fn card(_: f32, _: usize) {}
/// Bytes vitaGL still has for faces and pictures, and how many there are in all.
pub fn room() -> (usize, usize) {
    const ALL: c_int = 5;
    unsafe { (vglMemFree(ALL), vglMemTotal(ALL)) }
}
/// Bytes of the heap that are in use.
pub fn memory() -> usize {
    // newlib's `struct mallinfo`: ten sizes, the eighth being what was given out.
    #[repr(C)]
    struct Info([usize; 10]);
    unsafe extern "C" {
        fn mallinfo() -> Info;
    }
    unsafe { mallinfo() }.0[7]
}
/// The card's thread mostly waits for the card; what it does itself goes behind the meshes.
pub fn pin_card() {
    unsafe {
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), SCE_KERNEL_CPU_MASK_USER_2 as c_int);
        sceKernelChangeThreadPriority(sceKernelGetThreadId(), 165);
    }
}
/// The reader of sounds and music goes behind what draws the world, but before what makes new land.
pub fn pin_reader() {
    unsafe {
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), SCE_KERNEL_CPU_MASK_USER_2 as c_int);
        sceKernelChangeThreadPriority(sceKernelGetThreadId(), 170);
    }
}
/// The land's makers share the cores with the workers and the game, and step back whenever those have something to
/// do. The first core comes last: the game waits there for the screen and the GPU for a good part of each frame.
pub fn pin_maker(i: usize) {
    unsafe {
        let mask = [SCE_KERNEL_CPU_MASK_USER_1, SCE_KERNEL_CPU_MASK_USER_2, SCE_KERNEL_CPU_MASK_USER_0][i % 3];
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), mask as c_int);
        sceKernelChangeThreadPriority(sceKernelGetThreadId(), 180);
    }
}
/// Whether the GPU got the larger buffer for what it is about to draw.
static ROOMY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn gpu() -> &'static str {
    if ROOMY.load(std::sync::atomic::Ordering::Relaxed) { "GPU buffer 32 MB" } else { "GPU buffer 16 MB" }
}

fn read_touch() -> Option<[f32; 2]> {
    let mut t: SceTouchData = unsafe { std::mem::zeroed() };
    unsafe { sceTouchPeek(SCE_TOUCH_PORT_FRONT as _, &mut t, 1) };
    // The panel counts twice the screen's pixels.
    (t.reportNum > 0).then(|| [t.report[0].x as f32 / 2.0, t.report[0].y as f32 / 2.0])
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
        left: on(SCE_CTRL_LEFT),
        right: on(SCE_CTRL_RIGHT),
        start: on(SCE_CTRL_START),
        select: on(SCE_CTRL_SELECT),
        touch: read_touch(),
    }
}

/// The system's keyboard while it is open: what it writes into, which has to stay where it is.
struct Writing {
    title: Vec<u16>,
    first: Vec<u16>,
    text: Vec<u16>,
}
static WRITING: Mutex<Option<Box<Writing>>> = Mutex::new(None);
/// Opens the keyboard. Whether that went well.
pub fn ask(title: &str, first: &str, most: usize, lines: bool) -> bool {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut w = Box::new(Writing { title: wide(title), first: wide(first), text: vec![0; most + 1] });
    unsafe {
        let mut p: SceImeDialogParam = std::mem::zeroed();
        // What the header's inline sceImeDialogParamInit does.
        let common = &raw mut p.commonParam;
        p.sdkVersion = 0x0357_0011;
        (*common).magic = (SCE_COMMON_DIALOG_MAGIC_NUMBER as u32).wrapping_add(common as u32);
        // Every language the console has set up.
        p.supportedLanguages = 0x0001_ffff;
        p.languagesForced = 1;
        p.type_ = SCE_IME_TYPE_DEFAULT as _;
        p.option = if lines { SCE_IME_OPTION_MULTILINE as _ } else { 0 };
        p.dialogMode = SCE_IME_DIALOG_DIALOG_MODE_WITH_CANCEL as _;
        p.textBoxMode = SCE_IME_DIALOG_TEXTBOX_MODE_WITH_CLEAR as _;
        p.title = w.title.as_ptr().cast();
        p.maxTextLength = most as _;
        p.initialText = w.first.as_mut_ptr().cast();
        p.inputTextBuffer = w.text.as_mut_ptr().cast();
        let e = sceImeDialogInit(&p);
        if e < 0 {
            log(&format!("no keyboard: {e:#x}"));
            return false;
        }
    }
    *WRITING.lock().unwrap() = Some(w);
    true
}
/// Starts the game again, which opens the world that was chosen. Only comes back if that does not work.
pub fn restart() {
    log("starts again");
    let e = unsafe { sceAppMgrLoadExec(c"app0:eboot.bin".as_ptr(), std::ptr::null(), std::ptr::null()) };
    log(&format!("does not start again: {e:#x}"));
}
/// Something nobody can foresee.
pub fn chance() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64).wrapping_add(unsafe { sceKernelGetProcessTimeWide() }).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}
/// Whether the keyboard is open, and once it is closed what was written; `Some(None)` if it was given up.
pub fn asked() -> Option<Option<String>> {
    let mut open = WRITING.lock().unwrap();
    open.as_ref()?;
    unsafe {
        if sceImeDialogGetStatus() as i32 != SCE_COMMON_DIALOG_STATUS_FINISHED as i32 {
            return None;
        }
        let mut r: SceImeDialogResult = std::mem::zeroed();
        sceImeDialogGetResult(&mut r);
        let done = r.button as i32 == SCE_IME_DIALOG_BUTTON_ENTER as i32;
        sceImeDialogTerm();
        let w = open.take()?;
        let n = w.text.iter().position(|c| *c == 0).unwrap_or(w.text.len());
        Some(done.then(|| String::from_utf16_lossy(&w.text[..n])))
    }
}
pub fn asking() -> bool {
    WRITING.lock().unwrap().is_some()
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
        while sceMsgDialogGetStatus() == SCE_COMMON_DIALOG_STATUS_RUNNING as u32 {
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
    // The GPU first sorts a whole frame's corners into a buffer. When a wide view of plants overflows the usual
    // 16 MB, it draws the frame in several goes, which costs far more than what is over. Should a console not start
    // with a larger one, the file is still there at the next start, which then does without.
    let trying = format!("{DATA}/gpu-buffer-test");
    let roomy = !std::path::Path::new(&trying).exists() && std::fs::write(&trying, b"").is_ok();
    ROOMY.store(roomy, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        if roomy {
            vglSetParamBufferSize(32 << 20);
        }
        sceCtrlSetSamplingMode(SCE_CTRL_MODE_ANALOG_WIDE);
        sceTouchSetSamplingState(SCE_TOUCH_PORT_FRONT as _, SCE_TOUCH_SAMPLING_STATE_START as _);
        scePowerSetArmClockFrequency(444);
        scePowerSetBusClockFrequency(222);
        scePowerSetGpuClockFrequency(222);
        scePowerSetGpuXbarClockFrequency(166);
        sceKernelChangeThreadCpuAffinityMask(sceKernelGetThreadId(), SCE_KERNEL_CPU_MASK_USER_0 as c_int);
        // What it leaves alone: the threads' stacks, up to nine megabytes while the land's tables are read.
        vglInitExtended(0, 960, 544, 24 << 20, 0);
        // vitaGL has looked in ur0: by now; some consoles keep the compiler here.
        if shark_init(c"ux0:data/libshacccg.suprx".as_ptr()) < 0 {
            message("libshacccg.suprx was not found.\n\nInstall it with the ShaRKBR33D app, then start Horizon Vita again.");
            return;
        }
    }
    // Each stage is logged, so that a crash says how far the start got.
    log("start: vitaGL and the shader compiler");
    let mut app = match App::new() {
        Ok(a) => a,
        Err(e) => return message(&format!("Horizon Vita could not start.\n\n{e}")),
    };
    let now = || unsafe { sceKernelGetProcessTimeWide() };
    let (mut last, mut cpu, mut awake) = (now(), 0.0, 0);
    let (mut pace, mut rate) = (Pace::default(), 60);
    loop {
        let start = now();
        let dt = (start - last) as f32 * 1e-6;
        last = start;
        // The buttons belong to the keyboard while it is open.
        app.frame(&if asking() { Pad::default() } else { read_pad() }, dt, cpu);
        cpu = (now() - start) as f32 * 1e-6;
        unsafe {
            vglSwapBuffers(asking() as u8);
            awake += 1;
            if awake == 1 {
                log(&format!("start: first frame shown, {}", gpu()));
                if roomy {
                    let _ = std::fs::remove_file(&trying);
                }
            }
            if awake % 600 == 0 {
                sceKernelPowerTick(SCE_KERNEL_POWER_TICK_DISABLE_AUTO_SUSPEND);
            }
        }
        hold(&mut pace, &mut rate, app.rate());
    }
}
