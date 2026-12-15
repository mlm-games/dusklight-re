use std::path::PathBuf;
use std::sync::mpsc::Sender;

pub const EXTENSIONS: [&str; 7] = ["iso", "gcz", "nkit", "wbfs", "rvz", "ciso", "wia"];

pub enum DiscMsg {
    Picked(String),
    Ready(PathBuf),
}

pub fn spawn_picker(tx: Sender<Result<DiscMsg, String>>) {
    std::thread::spawn(move || {
        let _ = tx.send(pick_disc(&tx));
    });
}

fn pick_disc(tx: &Sender<Result<DiscMsg, String>>) -> Result<DiscMsg, String> {
    let file = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_single_file(
        rlobkit_dialogs::RlobKitType::Custom {
            extensions: EXTENSIONS.iter().map(|ext| ext.to_string()).collect(),
            mime_types: vec!["*/*".to_string()],
        },
    ))
    .map_err(|error| error.to_string())?;
    let Some(file) = file else {
        return Err("cancelled".to_string());
    };
    let name = file
        .name()
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("disc.iso")
        .to_string();
    let _ = tx.send(Ok(DiscMsg::Picked(name.clone())));
    Ok(DiscMsg::Ready(resolve_picked_file(&file, &name)?))
}

fn resolve_picked_file(
    file: &rlobkit_dialogs::PlatformFile,
    name: &str,
) -> Result<PathBuf, String> {
    if let Some(path) = file.path() {
        return Ok(path.to_path_buf());
    }
    let dir = files_dir().ok_or_else(|| "no files directory".to_string())?;
    let dest = dir.join(name);
    rlobkit_dialogs::RlobKit::read_file_to_path(file, &dest).map_err(|error| error.to_string())?;
    Ok(dest)
}

pub fn spawn_any_pick(tx: Sender<Option<PathBuf>>, extensions: Vec<String>) {
    std::thread::spawn(move || {
        let _ = tx.send(pick_any_file(extensions));
    });
}

fn pick_any_file(extensions: Vec<String>) -> Option<PathBuf> {
    let file = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_single_file(
        rlobkit_dialogs::RlobKitType::Custom {
            extensions,
            mime_types: vec!["*/*".to_string()],
        },
    ))
    .ok()??;
    let name = file
        .name()
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("picked.bin")
        .to_string();
    resolve_picked_file(&file, &name).ok()
}

pub fn spawn_save_target(
    tx: Sender<bool>,
    suggested_name: String,
    source_path: PathBuf,
) {
    std::thread::spawn(move || {
        let result = futures_lite::future::block_on(rlobkit_dialogs::RlobKit::open_file_saver(
            rlobkit_dialogs::SaveFileOptions {
                suggested_name: Some(suggested_name),
                ..Default::default()
            },
        ));
        let ok = match result {
            Ok(Some(target)) => {
                rlobkit_dialogs::RlobKit::write_file_from_path(&target, &source_path).is_ok()
            }
            _ => false,
        };
        let _ = tx.send(ok);
    });
}

pub fn remembered() -> Option<PathBuf> {
    let dir = files_dir()?;
    if let Ok(text) = std::fs::read_to_string(dir.join("disc.txt")) {
        let path = PathBuf::from(text.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        })
        .collect();
    entries.sort();
    entries.into_iter().next()
}

pub fn remember(path: &PathBuf) {
    if let Some(dir) = files_dir() {
        let _ = std::fs::write(dir.join("disc.txt"), format!("{}\n", path.display()));
    }
}

#[cfg(target_os = "android")]
pub(crate) fn files_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send(files_dir_jni());
            })
            .ok()?;
        rx.recv_timeout(std::time::Duration::from_secs(5)).ok().flatten()
    })
    .clone()
}

#[cfg(target_os = "android")]
fn files_dir_jni() -> Option<PathBuf> {
    use jni::objects::{JObject, JString};
    use jni::sys::jobject;

    let context = std::panic::catch_unwind(ndk_context::android_context).ok()?;
    let vm = unsafe { jni::JavaVM::from_raw(context.vm() as *mut jni::sys::JavaVM) };
    let dir = vm
        .attach_current_thread(|env| -> Result<PathBuf, jni::errors::Error> {
            let activity = unsafe { JObject::from_raw(env, context.context() as jobject) };
            let dir = env
                .call_method(
                    &activity,
                    jni::jni_str!("getFilesDir"),
                    jni::jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?;
            let path = env
                .call_method(
                    &dir,
                    jni::jni_str!("getAbsolutePath"),
                    jni::jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let text = JString::cast_local(env, path)?;
            let text: String = env.get_string(&text)?.into();
            Ok(PathBuf::from(text))
        })
        .ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(not(target_os = "android"))]
pub(crate) fn files_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|path| path.to_path_buf())
}
