#[cfg(not(target_os = "android"))]
fn main() -> anyhow::Result<()> {
    dusklight_host::run()
}

#[cfg(target_os = "android")]
fn main() {
    dusklight_host::android_main();
}
