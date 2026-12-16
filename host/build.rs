use std::path::PathBuf;

fn main() {
    let real_core = std::env::var_os("CARGO_FEATURE_REAL_CORE").is_some();
    if !real_core {
        return;
    }
    println!("cargo:rerun-if-env-changed=DUSK_GAME_LIB_DIR");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = std::env::var_os("DUSK_GAME_LIB_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let candidates = [
                manifest_dir.join("../build/recko-android"),
                manifest_dir.join("../build/paired-linux"),
                manifest_dir.join("../build/recko-linux"),
                manifest_dir.join("../build/paired-android"),
            ];
            candidates
                .into_iter()
                .find(|path| path.join("libdusklight_game.so").is_file())
        })
        .unwrap_or_else(|| manifest_dir.join("../build/recko-android"));
    let lib = dir.join("libdusklight_game.so");
    if !lib.is_file() {
        panic!(
            "dusklight_game library not found at {} — build the game library first (CMake target dusklight_game) or set DUSK_GAME_LIB_DIR",
            lib.display()
        );
    }
    let target = std::env::var("TARGET").unwrap_or_default();
    if !(target.contains("linux") || target.contains("android")) {
        panic!("real-core linking is only wired up for linux/android targets (got {target})");
    }
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=dusklight_game");
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    if !target.contains("android") {
        println!("cargo:rustc-link-arg=-Wl,--export-dynamic");
    }
}
