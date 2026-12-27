//! Links vitaGL and what it needs, in the order its samples do.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("vita") {
        return;
    }
    let libs = [
        "vitaGL", "vitashark", "SceShaccCgExt", "taihen_stub", "SceShaccCg_stub", "mathneon", "toloader", "SceAppMgr_stub", "SceAppUtil_stub",
        "SceCommonDialog_stub", "SceDisplay_stub", "SceGxm_stub", "SceKernelDmacMgr_stub", "SceKernelModulemgr_stub", "SceSysmodule_stub", "ScePower_stub", "stdc++", "m", "c",
    ];
    // Passed to the linker itself, after Rust's objects, and as one group: the libraries need one another.
    println!("cargo:rustc-link-arg-bins=-Wl,--start-group");
    for l in libs {
        println!("cargo:rustc-link-arg-bins=-l{l}");
    }
    println!("cargo:rustc-link-arg-bins=-Wl,--end-group");
    // Room after the code for what vita-elf-create writes there; without it that is a matter of luck.
    println!("cargo:rustc-link-arg-bins=-Wl,--defsym=__sce_headroom=0x10000");
    // vita-elf-create reads the stack size by name; nothing refers to it, so it is kept by hand.
    println!("cargo:rustc-link-arg-bins=-Wl,--require-defined=sceUserMainThreadStackSize");
}
