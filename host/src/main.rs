#[cfg(not(target_os = "android"))]
fn main() -> anyhow::Result<()> {
    dusklight_host::run()
}

#[cfg(target_os = "android")]
fn main() {
    // NativeActivity enters through the library's android_main export.
}
