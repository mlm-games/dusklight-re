use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
pub use console_host::storage::write_json;

pub type Changes = Map<String, Value>;

pub static DEFAULTS: LazyLock<Changes> =
    LazyLock::new(|| serde_json::from_str(include_str!("defaults.json")).unwrap());

const BINDINGS: [(&str, &str); 6] = [
    ("firstPersonCamera", "First Person Camera"),
    ("callMidna", "Call Midna"),
    ("openMapScreen", "Open Map Screen"),
    ("toggleMinimap", "Toggle Minimap"),
    ("openDusklightMenu", "Open Dusklight Menu"),
    ("turboButton", "Turbo Speed Button"),
];

pub fn directory() -> Option<PathBuf> {
    crate::storage::active().map(Path::to_path_buf)
}

pub fn backends() -> impl Iterator<Item = (&'static str, &'static str)> {
    use wgpu::Backends as B;
    let features = wgpu::Instance::enabled_backend_features();
    let gl = if cfg!(target_os = "android") { ("opengles", "OpenGL ES") } else { ("opengl", "OpenGL") };
    [
        (B::empty(), ("auto", "Auto")),
        (B::VULKAN, ("vulkan", "Vulkan")),
        (B::DX12, ("d3d12", "Direct3D 12")),
        (B::METAL, ("metal", "Metal")),
        (B::GL, gl),
        (B::BROWSER_WEBGPU, ("webgpu", "WebGPU")),
    ].into_iter().filter_map(move |(backend, names)| features.contains(backend).then_some(names))
}

pub fn effective(configured: &Value) -> Value {
    let mut settings = configured.clone();
    if settings["game.speedrunMode"] != true && settings["game.lastSelectedGameModeId"] == "vanilla_speedrun" {
        settings["game.lastSelectedGameModeId"] = json!("vanilla");
    }
    if settings["game.lastSelectedGameModeId"] == "vanilla_speedrun" {
        for name in [
            "enableTurboKeybind", "instantDeath", "noHeartDrops", "holdToMash", "fastTransitions",
            "autoSave", "sunsSong", "infiniteHearts", "infiniteArrows", "infiniteSeeds",
            "infiniteBombs", "infiniteOil", "infiniteOxygen", "infiniteRupees",
            "enableIndefiniteItemDrops", "moonJump", "superClawshot", "enableFastIronBoots",
            "canTransformAnywhere", "fastRoll", "fastSpinner", "invincibleEnemies", "easyQuickSpin",
            "infiniteEponaStamina", "noHitStun", "pauseOnFocusLost", "recordingMode", "debugFlyCam",
            "debugFlyCamLockEvents", "enableMoveLinkCombo", "enableTeleportCombo",
        ] {
            settings[format!("game.{name}")] = json!(false);
        }
        settings["backend.enableAdvancedSettings"] = json!(false);
        settings["game.damageMultiplier"] = json!(1);
        settings["game.alwaysGreatspin"] = json!(0);
        settings["game.armorRupeeDrain"] = json!(0);
    }
    settings
}

fn path() -> io::Result<PathBuf> {
    directory().map(|dir| dir.join("config.json"))
        .ok_or_else(|| io::Error::other("Could not locate the Dusklight data directory"))
}

fn read() -> io::Result<Changes> {
    console_host::storage::read_json(&path()?)
}

pub fn valid(key: &str, value: &Value) -> bool {
    if let Some(id) = key.strip_prefix("mod.").and_then(|k| k.strip_suffix(".enabled")) {
        return !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && value.is_boolean();
    }
    if !DEFAULTS.contains_key(key) { return false; }
    if key.starts_with("actionBindings.") {
        return value.as_i64().is_some_and(|button| (-1024..=1024).contains(&button));
    }
    if key == "backend.graphicsBackend" {
        return matches!(value.as_str(), Some("auto" | "opengl" | "opengles" | "vulkan" | "metal" | "d3d12" | "d3d11" | "webgpu" | "null"));
    }
    let range = match key {
        "video.uiScale" => Some((50., 200.)),
        "video.maxFrameRate" => Some((30., 540.)),
        "video.lastWindowWidth" | "video.lastWindowHeight" => Some((0., 65535.)),
        "game.internalResolutionScale" => Some((0., 12.)),
        "game.shadowResolutionMultiplier" | "game.damageMultiplier" => Some((1., 8.)),
        "game.freeCameraXSensitivity" | "game.freeCameraYSensitivity" | "game.hudScale" => Some((0.5, 2.)),
        "game.mouseCameraSensitivity" | "game.mouseAimSensitivity" | "game.touchCameraXSensitivity" |
        "game.touchCameraYSensitivity" | "game.gyroSensitivityX" | "game.gyroSensitivityY" |
        "game.gyroSensitivityRollgoal" => Some((0.25, 4.)),
        "game.gyroDeadband" => Some((0., 0.5)),
        "game.gyroSmoothing" | "game.bloomMultiplier" => Some((0., 1.)),
        key if key.starts_with("audio.") && key.ends_with("Volume") => Some((0., 100.)),
        _ => None,
    };
    if let Some((min, max)) = range && !value.as_f64().is_some_and(|x| (min..=max).contains(&x)) {
        return false;
    }
    let choices = match key {
        "game.language" => &[0, 1, 2, 3, 4, 6][..],
        "backend.cardFileType" | "game.resampler" => &[0, 1],
        "game.enableFrameInterpolation" | "game.bloomMode" | "game.depthOfFieldMode" |
        "game.menuScalingMode" | "game.touchTargeting" | "game.alwaysGreatspin" |
        "backend.isoVerification" => &[0, 1, 2],
        "game.disableLetterboxing" | "game.fpsOverlayCorner" | "audio.outputMode" => &[0, 1, 2, 3],
        "game.armorRupeeDrain" => &[0, 1, 2, 3, 4],
        _ => &[],
    };
    if !choices.is_empty() {
        return value.as_i64().is_some_and(|v| choices.contains(&v));
    }
    match DEFAULTS.get(key) {
        Some(Value::Number(n)) if n.is_f64() => value.as_f64().is_some_and(|v| (v as f32).is_finite()),
        Some(Value::Number(_)) => value.as_i64().is_some_and(|v| i32::try_from(v).is_ok()),
        Some(Value::Bool(_)) => value.is_boolean(),
        Some(Value::String(_)) => value.as_str().is_some_and(|text| !text.contains('\0')),
        Some(Value::Object(_)) => value["version"] == 1 && value["controls"].is_object(),
        _ => false,
    }
}

pub fn snapshot() -> Value {
    let mut values = DEFAULTS.clone();
    match read() {
        Ok(mut saved) => {
            if !saved.contains_key("backend.checkForModUpdates")
                && let Some(check) = saved.get("backend.checkForUpdates").cloned()
            {
                saved.insert("backend.checkForModUpdates".into(), check);
            }
            if let Some(v) = saved.get_mut("game.enableFrameInterpolation")
                && let Some(enabled) = v.as_bool()
            {
                *v = json!(if enabled { 2 } else { 0 });
            }
            values.extend(saved.into_iter().filter(|(key, value)| valid(key, value)));
        }
        Err(err) => log::error!("Could not read preferences: {err}"),
    }
    Value::Object(values)
}

pub fn commit(changes: &Changes) -> io::Result<()> {
    console_host::storage::update_json(&path()?, changes, valid)
}

pub fn binding_key(port: usize, action: usize) -> Option<String> {
    let (id, _) = BINDINGS.get(action)?;
    (port < 4).then(|| format!("actionBindings.{id}_port{port}"))
}

pub fn bindings(settings: &Value) -> Value {
    Value::Array(BINDINGS.iter().enumerate().map(|(action, &(_, name))| {
        let ports = (0..4).map(|port| settings[binding_key(port, action).unwrap()].clone()).collect::<Vec<_>>();
        json!({"name": name, "ports": ports})
    }).collect())
}

pub fn clear_port(port: usize) -> Changes {
    (0..BINDINGS.len()).filter_map(|action| binding_key(port, action))
        .map(|key| (key, json!(-1))).collect()
}

pub fn preset(classic: bool) -> Changes {
    let mut values = Changes::new();
    values.insert("backend.wasPresetChosen".into(), json!(true));
    for key in ["game.enableAchievementToasts", "game.enableControllerToasts",
        "game.hideTvSettingsScreen", "game.enableMenuPointer"] {
        values.insert(key.into(), json!(!classic));
    }
    for key in ["game.bloomMode", "game.depthOfFieldMode"] {
        values.insert(key.into(), json!(if classic { 1 } else { 2 }));
    }
    values.insert("game.internalResolutionScale".into(), json!(if classic { 1 } else { 0 }));
    values.insert("game.shadowResolutionMultiplier".into(), json!(if classic { 1 } else { 4 }));
    values.insert("game.menuScalingMode".into(), json!(if classic { 0 } else { 2 }));
    if classic {
        values.insert("video.lockAspectRatio".into(), json!(true));
    } else {
        for key in ["noReturnRupees", "disableRupeeCutscenes", "noSwordRecoil", "fastClimbing",
            "noMissClimbing", "fastTears", "biggerWallets", "invertCameraXAxis", "invertFirstPersonYAxis",
            "no2ndFishForCat", "buttonFishing", "enableQuickTransform", "instantSaves",
            "midnasLamentNonStop", "sunsSong", "enableGyroAim", "autoSave", "enhancedMapMenus"] {
            values.insert(format!("game.{key}"), json!(true));
        }
        values.insert("game.enableFrameInterpolation".into(), json!(2));
    }
    values
}
