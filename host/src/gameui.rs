use std::cell::RefCell;
use std::rc::Rc;

use repose_core::{
    Alignment, Color, Modifier, UnitExt, View, scroll::ScrollState,
};
use repose_ui::{
    BasicTextField, Box, Column, Row, Text, TextFieldConfig, TextFieldState, TextStyle, ViewExt,
    ZStack,
};
use serde_json::{json, Value};

pub const TEXT: Color = Color(224, 219, 200, 255);
pub const WHITE: Color = Color(255, 255, 255, 255);
pub const BLACK: Color = Color(0, 0, 0, 255);
pub const ACCENT: Color = Color(254, 230, 133, 255);
pub const MUTED: Color = Color(166, 160, 155, 255);
pub const POPUP_BG: Color = Color(20, 20, 20, 242);
const ROW_BG: Color = Color(38, 38, 36, 255);
const ROW_HOVER: Color = Color(71, 143, 255, 255);
const DISABLED: Color = Color(120, 118, 112, 255);

#[derive(Clone, Debug)]
pub enum Panel {
    Settings { tab: usize },
    Mods { online: bool, selected: Option<String> },
    Saves { save_name: String, backups_open: bool },
    Logs { filter: String },
    Console,
    Tuner,
    Warp { region: usize, map: usize, room: usize, point: usize, layer: i32, internal: bool },
    Controller { port: usize, capturing: Option<usize> },
    Achievements,
    EditorDev { tab: usize, picking: Option<String> },
}

#[derive(Clone, Debug)]
pub enum PanelAction {
    ClosePanel,
    OpenPanel(Panel),
    SetSetting(String, Value),
    DiscPick,
    EditTouchLayout,
    ToggleFullscreen,
    RestoreWindowSize,
    RestartToMenu,
    ResetGame,
    QuitGame,
    ResetRun,
    ModToggle(String, bool),
    ModUninstall(String),
    ModReload(String),
    ModInstallFile,
    QueueAction(String, i32),
    CatalogFetch,
    CatalogDetail(String),
    CatalogInstall,
    SaveDelete(String),
    SaveExport(String),
    SaveImport(String),
    SaveBackupCreate(String),
    SaveBackupRestore(String, String),
    SaveBackupDelete(String),
    LogsClear,
    ConsoleExec(String),
    WarpGo,
    BindCaptureStart(usize),
    BindClearPort(usize),
    AchievementClear(String),
    AchievementsClearAll,
    EditorSetNumber(String, i64),
    EditorSetString(String, String),
    EditorSetBool(String, bool),
    EditorToggleGroup(String, i32, bool),
    EditorItemBit(i32, bool),
    EditorItemsAll(bool),
    EditorBugToggle(i32, i32, bool),
    EditorPick(String, i64),
    MenuBarToggle,
    ConfirmMismatch,
    ModalClose,
}

#[derive(Clone)]
pub struct Modal {
    pub title: String,
    pub body: String,
    pub actions: Vec<(String, PanelAction)>,
}

#[derive(Clone)]
pub struct Toast {
    pub kind: String,
    pub title: String,
    pub content: String,
}

#[derive(Default)]
pub struct CatalogState {
    pub state: String,
    pub page: Option<Value>,
    pub error: String,
    pub search: String,
    pub category: String,
    pub sort: i32,
    pub page_num: i32,
    pub detail: Option<Value>,
    pub detail_loading: bool,
}

#[derive(Default)]
pub struct PanelData {
    pub panel: Option<Panel>,
    pub pending: Rc<RefCell<Option<PanelAction>>>,
    pub modal: Option<Modal>,
    pub menu_open: bool,
    pub settings: Option<Value>,
    pub mods: Option<Value>,
    pub saves: Option<Value>,
    pub logs: Vec<Value>,
    pub console_lines: Vec<String>,
    pub console_input: Rc<RefCell<TextFieldState>>,
    pub warp: Option<Value>,
    pub binds: Option<Value>,
    pub achievements: Option<Value>,
    pub editor: Option<Value>,
    pub catalog: CatalogState,
    pub toasts: Vec<Toast>,
    pub speedrun: bool,
    pub sentry_ok: bool,
    pub save_backups: Option<Value>,
    pub dp_size: (f32, f32),
    pub search_input: Rc<RefCell<TextFieldState>>,
    pub log_filter: Rc<RefCell<TextFieldState>>,
    pub editor_text: Rc<RefCell<TextFieldState>>,
    pub editor_text_key: String,
    pub scrolls: Rc<RefCell<std::collections::HashMap<String, Rc<ScrollState>>>>,
}

impl PanelData {
    pub fn act(&self, action: PanelAction) {
        *self.pending.borrow_mut() = Some(action);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Disabled {
    None,
    Speedrun,
    NotSpeedrun,
    Mobile,
    TouchOff,
    FreeCameraOff,
    GyroOff,
    RollgoalOff,
    MouseAimOff,
    MouseCameraOff,
    MouseBothOff,
    MinimalHudOn,
    InterpNotCapped,
    InputViewerOff,
    LiveSplit,
    RtaTimer,
}

#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Int { min: i64, max: i64, step: i64 },
    Percent { min: i64, max: i64, step: i64 },
    Enum(&'static [&'static str]),
    Special(&'static str),
}

struct Row {
    key: &'static str,
    label: &'static str,
    kind: Kind,
    disabled: Disabled,
}

const fn b(key: &'static str, label: &'static str) -> Row {
    Row { key, label, kind: Kind::Bool, disabled: Disabled::None }
}
const fn bs(key: &'static str, label: &'static str, disabled: Disabled) -> Row {
    Row { key, label, kind: Kind::Bool, disabled }
}
const fn pct(key: &'static str, label: &'static str, min: i64, max: i64, step: i64) -> Row {
    Row { key, label, kind: Kind::Percent { min, max, step }, disabled: Disabled::None }
}
const fn pctd(key: &'static str, label: &'static str, min: i64, max: i64, step: i64, disabled: Disabled) -> Row {
    Row { key, label, kind: Kind::Percent { min, max, step }, disabled }
}
const fn introw(key: &'static str, label: &'static str, min: i64, max: i64, step: i64) -> Row {
    Row { key, label, kind: Kind::Int { min, max, step }, disabled: Disabled::None }
}
const fn en(key: &'static str, label: &'static str, options: &'static [&'static str]) -> Row {
    Row { key, label, kind: Kind::Enum(options), disabled: Disabled::None }
}
const fn sp(key: &'static str, label: &'static str, id: &'static str) -> Row {
    Row { key, label, kind: Kind::Special(id), disabled: Disabled::None }
}

const BLOOM_LABELS: &[&str] = &["Off", "Classic", "Dusklight"];
const RESAMPLER_LABELS: &[&str] = &["Bilinear", "Area"];
const INTERP_LABELS: &[&str] = &["Off", "Capped", "Unlimited"];
const LETTERBOX_LABELS: &[&str] = &["Off", "On", "Only During Gameplay", "Only During Cutscenes"];
const AUDIO_OUT_LABELS: &[&str] = &["Stereo (Speakers)", "Stereo (Headphones)", "5.1 Surround", "7.1 Surround"];
const CARD_LABELS: &[&str] = &["Card Image", "GCI Folder"];
const LANG_LABELS: &[&str] = &["English", "German", "French", "Spanish", "Italian", "Japanese"];
const TARGET_LABELS: &[&str] = &["Hybrid", "Hold", "Switch"];
const MENU_SCALING_LABELS: &[&str] = &["GameCube", "Wii", "Dusklight"];
const GREATSPIN_LABELS: &[&str] = &["Off", "After Learning Skill", "Always"];
const ARMOR_LABELS: &[&str] = &["Normal", "On Damage", "Double Defense", "Invincible", "Cosmetic"];
const BACKEND_LABELS: &[&str] = &["Auto", "Vulkan", "DX12", "Metal", "OpenGL"];

struct Section {
    title: &'static str,
    rows: &'static [Row],
}

struct Tab {
    name: &'static str,
    sections: &'static [Section],
}

const PRELAUNCH_TAB: Tab = Tab {
    name: "Prelaunch",
    sections: &[
        Section { title: "Disc", rows: &[
            sp("backend.isoPath", "Disc Image", "disc"),
            sp("dataFolder", "Data Folder", "datafolder"),
        ]},
        Section { title: "General", rows: &[
            en("game.language", "Language", LANG_LABELS),
            en("backend.graphicsBackend", "Graphics Backend", BACKEND_LABELS),
            en("backend.cardFileType", "Save File Type", CARD_LABELS),
            sp("saveManager", "Open Save Manager", "savemanager"),
        ]},
    ],
};

const VIDEO_TAB: Tab = Tab {
    name: "Video",
    sections: &[
        Section { title: "Display", rows: &[
            sp("video.enableFullscreen", "Toggle Fullscreen", "fullscreen"),
            sp("restoreWindowSize", "Restore Default Window Size", "restorewin"),
            b("video.enableVsync", "Enable VSync"),
            b("video.lockAspectRatio", "Lock 4:3 Aspect Ratio"),
            bs("game.pauseOnFocusLost", "Pause on Focus Lost", Disabled::Mobile),
            sp("fpsOverlay", "Show FPS Counter", "fpsoverlay"),
            bs("video.rememberWindowSize", "Remember Window Size", Disabled::Mobile),
            introw("video.uiScale", "UI Scale", 50, 200, 25),
        ]},
        Section { title: "Resolution", rows: &[
            introw("game.internalResolutionScale", "Internal Resolution", 0, 12, 1),
            introw("game.shadowResolutionMultiplier", "Shadow Resolution", 1, 8, 1),
            en("game.resampler", "Output Resampling", RESAMPLER_LABELS),
        ]},
        Section { title: "Post-Processing", rows: &[
            en("game.bloomMode", "Bloom", BLOOM_LABELS),
            pct("game.bloomMultiplier", "Bloom Brightness", 0, 100, 10),
            en("game.depthOfFieldMode", "Depth of Field", BLOOM_LABELS),
        ]},
        Section { title: "Rendering", rows: &[
            b("game.enableTextureReplacements", "Enable Texture Replacements"),
            sp("graphicsTuner", "Graphics Tuner", "tuner"),
            en("game.enableFrameInterpolation", "Unlock Framerate", INTERP_LABELS),
            Row { key: "video.maxFrameRate", label: "Framerate Cap", kind: Kind::Int { min: 30, max: 540, step: 1 }, disabled: Disabled::InterpNotCapped },
            b("game.enableMapBackground", "Enable Mini-Map Shadows"),
            b("game.disableCutscenePillarboxing", "Disable Cutscene Pillarboxing"),
            en("game.disableLetterboxing", "Disable Letterboxing", LETTERBOX_LABELS),
        ]},
    ],
};

const INPUT_TAB: Tab = Tab {
    name: "Input",
    sections: &[
        Section { title: "Inputs", rows: &[
            sp("configureInputs", "Configure Inputs", "controller"),
            b("game.allowBackgroundInput", "Allow Background Inputs"),
        ]},
        Section { title: "Touch", rows: &[
            b("game.enableTouchControls", "Touch Controls"),
            sp("touchLayout", "Customize Layout", "touchlayout"),
            en("game.touchTargeting", "Touch Targeting", TARGET_LABELS),
            pctd("game.touchCameraXSensitivity", "Touch Camera X Sensitivity", 25, 400, 5, Disabled::TouchOff),
            pctd("game.touchCameraYSensitivity", "Touch Camera Y Sensitivity", 25, 400, 5, Disabled::TouchOff),
        ]},
        Section { title: "Camera", rows: &[
            b("game.freeCamera", "Free Camera"),
            pctd("game.freeCameraXSensitivity", "Free Camera X Sensitivity", 50, 200, 5, Disabled::FreeCameraOff),
            pctd("game.freeCameraYSensitivity", "Free Camera Y Sensitivity", 50, 200, 5, Disabled::FreeCameraOff),
            b("game.invertCameraXAxis", "Invert Camera X Axis"),
            bs("game.invertCameraYAxis", "Invert Camera Y Axis", Disabled::FreeCameraOff),
            b("game.invertFirstPersonXAxis", "Invert First Person X Axis"),
            b("game.invertFirstPersonYAxis", "Invert First Person Y Axis"),
        ]},
        Section { title: "Gyro", rows: &[
            b("game.enableGyroAim", "Gyro Aim"),
            b("game.enableGyroRollgoal", "Gyro Rollgoal"),
            pctd("game.gyroSensitivityY", "Gyro Pitch Sensitivity", 25, 400, 5, Disabled::GyroOff),
            pctd("game.gyroSensitivityX", "Gyro Yaw Sensitivity", 25, 400, 5, Disabled::GyroOff),
            pctd("game.gyroSensitivityRollgoal", "Rollgoal Sensitivity", 25, 400, 5, Disabled::RollgoalOff),
            pctd("game.gyroDeadband", "Gyro Deadband", 0, 50, 1, Disabled::GyroOff),
            pctd("game.gyroSmoothing", "Gyro Smoothing", 0, 100, 1, Disabled::GyroOff),
            bs("game.gyroInvertPitch", "Invert Gyro Pitch", Disabled::GyroOff),
            bs("game.gyroInvertYaw", "Invert Gyro Yaw", Disabled::GyroOff),
        ]},
        Section { title: "Mouse", rows: &[
            b("game.enableMouseAim", "Mouse Aim"),
            b("game.enableMouseCamera", "Mouse Camera"),
            pctd("game.mouseAimSensitivity", "Mouse Aim Sensitivity", 25, 400, 5, Disabled::MouseAimOff),
            pctd("game.mouseCameraSensitivity", "Mouse Camera Sensitivity", 25, 400, 5, Disabled::MouseCameraOff),
            bs("game.invertMouseY", "Invert Mouse Y", Disabled::MouseBothOff),
        ]},
        Section { title: "Gameplay", rows: &[
            b("game.enableMenuPointer", "Mouse/Touch in Menus"),
            b("game.invertAirSwimX", "Invert Air/Swim X Axis"),
            b("game.invertAirSwimY", "Invert Air/Swim Y Axis"),
            b("game.swapDirectSelect", "Swap Direct Select Input"),
        ]},
        Section { title: "Tools", rows: &[
            bs("game.enableTurboKeybind", "Turbo Key", Disabled::Speedrun),
            b("game.enableResetKeybind", "Reset Key (Ctrl+R)"),
        ]},
    ],
};

const AUDIO_TAB: Tab = Tab {
    name: "Audio",
    sections: &[
        Section { title: "Output", rows: &[
            en("audio.outputMode", "Output Mode", AUDIO_OUT_LABELS),
        ]},
        Section { title: "Volume", rows: &[
            introw("audio.masterVolume", "Master Volume", 0, 100, 1),
            introw("audio.mainMusicVolume", "Main Music Volume", 0, 100, 1),
        ]},
        Section { title: "Effects", rows: &[
            b("audio.enableReverb", "Enable Reverb"),
            b("audio.menuSounds", "Dusklight Menu Sounds"),
        ]},
        Section { title: "Tweaks", rows: &[
            b("game.noLowHpSound", "No Low HP Sound"),
            b("game.midnasLamentNonStop", "Non-Stop Midna's Lament"),
        ]},
    ],
};

const GAMEPLAY_TAB: Tab = Tab {
    name: "Gameplay",
    sections: &[
        Section { title: "General", rows: &[
            b("game.enableMirrorMode", "Mirror Mode"),
            b("game.minimalHUD", "Minimal HUD"),
            pctd("game.hudScale", "HUD Scale", 50, 200, 5, Disabled::MinimalHudOn),
            b("game.restoreWiiGlitches", "Restore Wii 1.0 Glitches"),
            b("game.enableLinkDollRotation", "Enable Rotating Link Doll"),
            b("game.removeQuestMapMarkers", "Hide Owl Statue Markers"),
        ]},
        Section { title: "Difficulty", rows: &[
            Row { key: "game.damageMultiplier", label: "Damage Multiplier", kind: Kind::Int { min: 1, max: 8, step: 1 }, disabled: Disabled::Speedrun },
            bs("game.instantDeath", "Instant Death", Disabled::Speedrun),
            bs("game.noHeartDrops", "No Heart Drops", Disabled::Speedrun),
        ]},
        Section { title: "Quality of Life", rows: &[
            b("game.biggerWallets", "Bigger Wallets"),
            b("game.disableRupeeCutscenes", "Disable Rupee Cutscenes"),
            bs("game.fastTransitions", "Faster Scene Transitions", Disabled::Speedrun),
            b("game.fastClimbing", "Faster Climbing"),
            b("game.fastTears", "Faster Tears of Light"),
            bs("game.autoSave", "Autosave", Disabled::Speedrun),
            b("game.instantSaves", "Instant Saves"),
            b("game.instantText", "Hold B for Instant Text"),
            bs("game.holdToMash", "Hold Button to Mash", Disabled::Speedrun),
            b("game.noMissClimbing", "No Climbing Miss Animation"),
            b("game.noReturnRupees", "No Rupee Returns"),
            b("game.noSwordRecoil", "No Sword Recoil"),
            b("game.no2ndFishForCat", "No 2nd Fish for Cat"),
            b("game.buttonFishing", "Button Fishing"),
            b("game.enhancedMapMenus", "Show Poe Count on Map"),
            bs("game.sunsSong", "Sun's Song (R+X)", Disabled::Speedrun),
            b("game.enableQuickTransform", "Quick Transform (R+Y)"),
            b("game.aimingReticle", "Aiming Reticle"),
            b("game.noHitStun", "No Hit Stun"),
        ]},
        Section { title: "Speedrunning", rows: &[
            b("game.speedrunMode", "Speedrun Mode"),
            bs("game.liveSplitEnabled", "LiveSplit Connection", Disabled::LiveSplit),
            bs("game.showSpeedrunRTATimer", "Show RTA", Disabled::NotSpeedrun),
        ]},
    ],
};

const CHEATS_TAB: Tab = Tab {
    name: "Cheats",
    sections: &[
        Section { title: "Resources", rows: &[
            bs("game.infiniteHearts", "Infinite Hearts", Disabled::Speedrun),
            bs("game.infiniteArrows", "Infinite Arrows", Disabled::Speedrun),
            bs("game.infiniteSeeds", "Infinite Seeds", Disabled::Speedrun),
            bs("game.infiniteBombs", "Infinite Bombs", Disabled::Speedrun),
            bs("game.infiniteOil", "Infinite Oil", Disabled::Speedrun),
            bs("game.infiniteOxygen", "Infinite Oxygen", Disabled::Speedrun),
            bs("game.infiniteRupees", "Infinite Rupees", Disabled::Speedrun),
            bs("game.enableIndefiniteItemDrops", "No Item Timer", Disabled::Speedrun),
        ]},
        Section { title: "Abilities", rows: &[
            bs("game.moonJump", "Moon Jump (R+A)", Disabled::Speedrun),
            bs("game.easyQuickSpin", "Easy Quick Spin (R+B)", Disabled::Speedrun),
            bs("game.superClawshot", "Super Clawshot", Disabled::Speedrun),
            Row { key: "game.alwaysGreatspin", label: "Always Greatspin", kind: Kind::Enum(GREATSPIN_LABELS), disabled: Disabled::Speedrun },
            bs("game.enableFastIronBoots", "Fast Iron Boots", Disabled::Speedrun),
            bs("game.canTransformAnywhere", "Can Transform Anywhere", Disabled::Speedrun),
            bs("game.fastRoll", "Fast Roll", Disabled::Speedrun),
            bs("game.fastSpinner", "Fast Spinner", Disabled::Speedrun),
            Row { key: "game.armorRupeeDrain", label: "Magic Armor Behavior", kind: Kind::Enum(ARMOR_LABELS), disabled: Disabled::Speedrun },
            bs("game.invincibleEnemies", "Invincible Enemies", Disabled::Speedrun),
            bs("game.infiniteEponaStamina", "Infinite Epona Stamina", Disabled::Speedrun),
        ]},
    ],
};

const INTERFACE_TAB: Tab = Tab {
    name: "Interface",
    sections: &[
        Section { title: "Dusklight", rows: &[
            sp("openDataFolder", "Open Data Folder", "opendata"),
            sp("restartToMenu", "Restart to Main Menu", "restarttomenu"),
            sp("notifications", "Notifications", "notifications"),
            sp("crashReporting", "Crash Reporting", "sentry"),
            b("backend.skipPreLaunchUI", "Skip Dusklight Main Menu"),
            b("backend.showPipelineCompilation", "Show Shader Compilation"),
            b("backend.checkForUpdates", "Check for Dusklight Updates"),
            b("game.enableDiscordPresence", "Enable Discord Rich Presence"),
            bs("backend.enableAdvancedSettings", "Enable Advanced Settings", Disabled::Speedrun),
            b("game.showInputViewer", "Show Input Viewer"),
            bs("game.showInputViewerGyro", "Show Gyro Input Viewer", Disabled::InputViewerOff),
        ]},
        Section { title: "Game", rows: &[
            en("game.menuScalingMode", "Menu Scaling Mode", MENU_SCALING_LABELS),
            b("game.hideTvSettingsScreen", "Skip TV Settings Screen"),
            bs("game.recordingMode", "Recording Mode", Disabled::Speedrun),
        ]},
    ],
};

const TOOLS_TAB: Tab = Tab {
    name: "Tools",
    sections: &[
        Section { title: "Link", rows: &[
            bs("game.enableMoveLinkCombo", "Move Link (L+R+Y)", Disabled::Speedrun),
            bs("game.enableTeleportCombo", "Teleport (R+D-pad Up/Down)", Disabled::Speedrun),
        ]},
    ],
};

const TABS: &[Tab] = &[PRELAUNCH_TAB, VIDEO_TAB, INPUT_TAB, AUDIO_TAB, GAMEPLAY_TAB, CHEATS_TAB, INTERFACE_TAB, TOOLS_TAB];

fn setting_get<'a>(data: &'a PanelData, key: &str) -> Option<&'a Value> {
    data.settings.as_ref().and_then(|root| root.get(key))
}

fn truthy(data: &PanelData, key: &str) -> bool {
    setting_get(data, key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn is_disabled(data: &PanelData, rule: Disabled) -> bool {
    match rule {
        Disabled::None => false,
        Disabled::Speedrun => data.speedrun,
        Disabled::NotSpeedrun => !data.speedrun,
        Disabled::Mobile => cfg!(target_os = "android"),
        Disabled::TouchOff => !truthy(data, "game.enableTouchControls"),
        Disabled::FreeCameraOff => !truthy(data, "game.freeCamera"),
        Disabled::GyroOff => !truthy(data, "game.enableGyroAim") && !truthy(data, "game.enableGyroRollgoal"),
        Disabled::RollgoalOff => !truthy(data, "game.enableGyroRollgoal"),
        Disabled::MouseAimOff => !truthy(data, "game.enableMouseAim"),
        Disabled::MouseCameraOff => !truthy(data, "game.enableMouseCamera"),
        Disabled::MouseBothOff => !truthy(data, "game.enableMouseAim") || !truthy(data, "game.enableMouseCamera"),
        Disabled::MinimalHudOn => truthy(data, "game.minimalHUD"),
        Disabled::InterpNotCapped => setting_get(data, "game.enableFrameInterpolation").and_then(|v| v.as_i64()) != Some(1),
        Disabled::InputViewerOff => !truthy(data, "game.showInputViewer"),
        Disabled::LiveSplit => cfg!(target_os = "android") || !data.speedrun,
        Disabled::RtaTimer => !data.speedrun,
    }
}

fn window_box(title: &str, data: &PanelData, content: View) -> View {
    let close = data.pending.clone();
    let width = (data.dp_size.0 - 24.0).min(920.0).max(280.0);
    let height = (data.dp_size.1 - 24.0).min(620.0).max(240.0);
    Box(Modifier::new()
        .fill_max_size()
        .background(Color(0, 0, 0, 120))
        .content_alignment(Alignment::Center))
    .child(
        Box(Modifier::new()
            .width(width.dp())
            .height(height.dp())
            .clip_rounded(14.dp())
            .background(POPUP_BG)
            .border(1.dp(), Color(255, 255, 255, 60), 14.dp()))
        .child(
            Column(Modifier::new().fill_max_size().padding(20.dp()).gap(12.dp())).child(vec![
                Row(Modifier::new().fill_max_width()).child(vec![
                    Text(title.to_string())
                        .font_family("Fira Sans Condensed")
                        .size(26.sp())
                        .color(ACCENT)
                        .single_line()
                        .modifier(Modifier::new().weight(1.0)),
                    Box(Modifier::new()
                        .width(40.dp())
                        .height(40.dp())
                        .clip_rounded(8.dp())
                        .background(ROW_BG)
                        .content_alignment(Alignment::Center)
                        .on_click(move || {
                            *close.borrow_mut() = Some(PanelAction::ClosePanel);
                            repose_core::request_frame();
                        }))
                    .child(Text("X".to_string()).font_family("Fira Sans Condensed").size(20.sp()).color(WHITE).single_line()),
                ]),
                content,
            ]),
        ),
    )
}

fn scroll_state_for(data: &PanelData) -> Rc<ScrollState> {
    let key = match &data.panel {
        Some(Panel::Settings { tab }) => format!("settings{tab}"),
        Some(Panel::Mods { online, .. }) => format!("mods{online}"),
        Some(Panel::Saves { .. }) => "saves".to_string(),
        Some(Panel::Logs { .. }) => "logs".to_string(),
        Some(Panel::Console) => "console".to_string(),
        Some(Panel::Tuner) => "tuner".to_string(),
        Some(Panel::Warp { .. }) => "warp".to_string(),
        Some(Panel::Controller { port, .. }) => format!("controller{port}"),
        Some(Panel::Achievements) => "achievements".to_string(),
        Some(Panel::EditorDev { tab, picking }) => {
            format!("editor{tab}:{}", picking.as_deref().unwrap_or(""))
        }
        None => "none".to_string(),
    };
    data.scrolls
        .borrow_mut()
        .entry(key)
        .or_insert_with(|| Rc::new(ScrollState::new()))
        .clone()
}

fn tabbed_box(title: &str, data: &PanelData, tab_row: View, rows: Vec<View>) -> View {
    window_box(
        title,
        data,
        Column(Modifier::new().fill_max_size().gap(12.dp())).child(vec![
            tab_row,
            Box(Modifier::new().fill_max_width().weight(1.0))
                .child(scroll_column(data, rows)),
        ]),
    )
}

fn scroll_column(data: &PanelData, children: Vec<View>) -> View {
    repose_ui::scroll::ScrollArea(
        Modifier::new().fill_max_size(),
        scroll_state_for(data),
        Column(Modifier::new().fill_max_width().gap(6.dp())).child(children),
    )
}

fn row_button(label: String, value: String, disabled: bool, pending: &Rc<RefCell<Option<PanelAction>>>, action: PanelAction) -> View {
    let pending = pending.clone();
    Box(Modifier::new()
        .fill_max_width()
        .height(44.dp())
        .clip_rounded(8.dp())
        .background(if disabled { Color(30, 30, 28, 255) } else { ROW_BG })
        .padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 6.dp(), bottom: 6.dp() })
        .on_click(move || {
            if !disabled {
                *pending.borrow_mut() = Some(action.clone());
                repose_core::request_frame();
            }
        }))
    .child(
        Row(Modifier::new().fill_max_width()).child(vec![
            Text(label)
                .font_family("Fira Sans Condensed")
                .size(19.sp())
                .color(if disabled { DISABLED } else { TEXT })
                .single_line()
                .modifier(Modifier::new().weight(1.0)),
            Text(value)
                .font_family("Fira Sans Condensed")
                .size(19.sp())
                .color(if disabled { DISABLED } else { ACCENT })
                .single_line(),
        ]),
    )
}

fn section_title(title: &str) -> View {
    Text(title.to_string())
        .font_family("Fira Sans Condensed")
        .size(17.sp())
        .color(ACCENT)
        .single_line()
        .modifier(Modifier::new().padding_values(repose_core::PaddingValues { top: 10.dp(), bottom: 2.dp(), left: 2.dp(), right: 0.dp() }))
}

fn setting_row_view(data: &PanelData, row: &Row) -> View {
    let disabled = is_disabled(data, row.disabled);
    let value = setting_get(data, row.key);
    let pending = data.pending.clone();
    match row.kind {
        Kind::Bool => {
            let on = value.and_then(|v| v.as_bool()).unwrap_or(false);
            row_button(
                row.label.to_string(),
                if on { "On" } else { "Off" }.to_string(),
                disabled,
                &pending,
                PanelAction::SetSetting(row.key.to_string(), json!(!on)),
            )
        }
        Kind::Int { min, max, step } => {
            let current = value.and_then(|v| v.as_i64()).unwrap_or(min);
            let next = if current + step > max { min } else { current + step };
            row_button(
                row.label.to_string(),
                format!("{current}"),
                disabled,
                &pending,
                PanelAction::SetSetting(row.key.to_string(), json!(next)),
            )
        }
        Kind::Percent { min, max, step } => {
            let current_f = value.and_then(|v| v.as_f64()).unwrap_or(1.0);
            let current = (current_f * 100.0 + 0.5) as i64;
            let next = if current + step > max { min } else { current + step };
            row_button(
                row.label.to_string(),
                format!("{current}%"),
                disabled,
                &pending,
                PanelAction::SetSetting(row.key.to_string(), json!(next as f64 / 100.0)),
            )
        }
        Kind::Enum(options) => {
            let current = value.and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
            let label = options.get(current).copied().unwrap_or("?");
            let next = ((current + 1) % options.len()) as i64;
            row_button(
                row.label.to_string(),
                label.to_string(),
                disabled,
                &pending,
                PanelAction::SetSetting(row.key.to_string(), json!(next)),
            )
        }
        Kind::Special(id) => {
            let (display, action) = special_row(data, row, id);
            row_button(row.label.to_string(), display, disabled, &pending, action)
        }
    }
}

fn special_row(data: &PanelData, row: &Row, id: &str) -> (String, PanelAction) {
    match id {
        "savemanager" => (
            "›".to_string(),
            PanelAction::OpenPanel(Panel::Saves { save_name: String::new(), backups_open: false }),
        ),
        "tuner" => ("›".to_string(), PanelAction::OpenPanel(Panel::Tuner)),
        "disc" => (
            setting_get(data, "backend.isoPath")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.rsplit('/').next().unwrap_or(s).to_string())
                .unwrap_or_else(|| "(none)".to_string()),
            PanelAction::DiscPick,
        ),
        "datafolder" => ("›".to_string(), PanelAction::SetSetting("__openDataFolder".into(), json!(true))),
        "fullscreen" => (
            if truthy(data, "video.enableFullscreen") { "On" } else { "Off" }.to_string(),
            PanelAction::ToggleFullscreen,
        ),
        "restorewin" => ("".to_string(), PanelAction::RestoreWindowSize),
        "fpsoverlay" => {
            let on = truthy(data, "game.enableFpsOverlay");
            let corner = setting_get(data, "game.fpsOverlayCorner").and_then(|v| v.as_i64()).unwrap_or(0);
            let names = ["Top Left", "Top Right", "Bottom Left", "Bottom Right"];
            let label = if on {
                names.get(corner as usize).copied().unwrap_or("Top Left").to_string()
            } else {
                "Off".to_string()
            };
            (label, PanelAction::SetSetting("__fpsCycle".into(), json!(true)))
        }
        "controller" => ("›".to_string(), PanelAction::OpenPanel(Panel::Controller { port: 0, capturing: None })),
        "touchlayout" => ("›".to_string(), PanelAction::EditTouchLayout),
        "opendata" => ("›".to_string(), PanelAction::SetSetting("__openDataFolder".into(), json!(true))),
        "restarttomenu" => ("›".to_string(), PanelAction::SetSetting("__restartToMenu".into(), json!(true))),
        "notifications" => {
            let ach = truthy(data, "game.enableAchievementToasts");
            let ctl = truthy(data, "game.enableControllerToasts");
            let label = if ach && ctl { "All" } else if !ach && !ctl { "Off" } else { "Some" };
            (label.to_string(), PanelAction::SetSetting("__notifCycle".into(), json!(true)))
        }
        "sentry" => (
            if data.sentry_ok { "On" } else { "Off" }.to_string(),
            PanelAction::SetSetting("__sentryToggle".into(), json!(true)),
        ),
        _ => (row.label.to_string(), PanelAction::ClosePanel),
    }
}

fn settings_view(data: &PanelData, tab_index: usize) -> View {
    let tab = &TABS[tab_index.min(TABS.len() - 1)];
    let mut tab_row = vec![];
    for (i, t) in TABS.iter().enumerate() {
        let pending = data.pending.clone();
        let active = i == tab_index;
        tab_row.push(
            Box(Modifier::new()
                .clip_rounded(8.dp())
                .background(if active { ACCENT } else { ROW_BG })
                .padding_values(repose_core::PaddingValues { left: 12.dp(), right: 12.dp(), top: 4.dp(), bottom: 4.dp() })
                .on_click(move || {
                    *pending.borrow_mut() = Some(PanelAction::SetSetting(format!("__tab{i}"), json!(true)));
                    repose_core::request_frame();
                }))
            .child(
                Text(t.name.to_string())
                    .font_family("Fira Sans Condensed")
                    .size(17.sp())
                    .color(if active { BLACK } else { TEXT })
                    .single_line(),
            ),
        );
    }
    let tab_row_view = Row(Modifier::new().gap(8.dp())).child(tab_row);
    let mut rows = vec![];
    for section in tab.sections {
        rows.push(section_title(section.title));
        for row in section.rows {
            rows.push(setting_row_view(data, row));
        }
    }
    tabbed_box("Settings", data, tab_row_view, rows)
}

fn mods_view(data: &PanelData, online: bool, selected: &Option<String>) -> View {
    let pending = data.pending.clone();
    let selected = selected.clone();
    let tab_row = Row(Modifier::new().gap(8.dp())).child(vec![
        Box(Modifier::new().clip_rounded(8.dp()).background(if !online { ACCENT } else { ROW_BG }).padding_values(repose_core::PaddingValues { left: 12.dp(), right: 12.dp(), top: 4.dp(), bottom: 4.dp() })
            .on_click({ let p = pending.clone(); let sel = selected.clone(); move || { *p.borrow_mut() = Some(PanelAction::OpenPanel(Panel::Mods { online: false, selected: sel.clone() })); repose_core::request_frame(); } }))
        .child(Text("Installed".to_string()).font_family("Fira Sans Condensed").size(17.sp()).color(if !online { BLACK } else { TEXT }).single_line()),
        Box(Modifier::new().clip_rounded(8.dp()).background(if online { ACCENT } else { ROW_BG }).padding_values(repose_core::PaddingValues { left: 12.dp(), right: 12.dp(), top: 4.dp(), bottom: 4.dp() })
            .on_click({ let p = pending.clone(); let sel = selected.clone(); move || { *p.borrow_mut() = Some(PanelAction::OpenPanel(Panel::Mods { online: true, selected: sel.clone() })); repose_core::request_frame(); } }))
        .child(Text("Online".to_string()).font_family("Fira Sans Condensed").size(17.sp()).color(if online { BLACK } else { TEXT }).single_line()),
    ]);
    let mut rows = vec![];
    if !online {
        rows.push(row_button("Install from file".into(), "".into(), false, &data.pending, PanelAction::ModInstallFile));
        if let Some(mods) = data.mods.as_ref().and_then(|m| m.get("mods")).and_then(|m| m.as_array()) {
            if mods.is_empty() {
                rows.push(section_title("No mods installed."));
            }
            for entry in mods {
                let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let version = entry.get("version").and_then(|v| v.as_str()).unwrap_or("");
                let enabled = entry.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                let failed = entry.get("loadFailed").and_then(|v| v.as_bool()).unwrap_or(false);
                let suspended = entry.get("suspended").and_then(|v| v.as_bool()).unwrap_or(false);
                let badge = if failed { " (failed)" } else if suspended { " (suspended)" } else { "" };
                rows.push(row_button(
                    format!("{name} v{version}{badge}"),
                    if enabled { "On" } else { "Off" }.into(),
                    false,
                    &data.pending,
                    PanelAction::ModToggle(id.clone(), !enabled),
                ));
                if selected.as_deref() == Some(id.as_str()) {
                    let desc = entry.get("description").and_then(|v| v.as_str()).unwrap_or("");
                    if !desc.is_empty() {
                        rows.push(Text(desc.to_string()).font_family("Fira Sans").size(15.sp()).color(MUTED).modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 0.dp(), bottom: 4.dp() })));
                    }
                    rows.push(row_button("Reload".into(), "".into(), false, &data.pending, PanelAction::ModReload(id.clone())));
                    rows.push(row_button("Logs".into(), "".into(), false, &data.pending, PanelAction::OpenPanel(Panel::Logs { filter: id.clone() })));
                    let can_uninstall = entry.get("canUninstall").and_then(|v| v.as_bool()).unwrap_or(false);
                    rows.push(row_button("Uninstall".into(), "".into(), !can_uninstall, &data.pending, PanelAction::ModUninstall(id.clone())));
                } else {
                    let p = data.pending.clone();
                    let sid = id.clone();
                    rows.push(
                        Box(Modifier::new().fill_max_width().height(28.dp()).on_click(move || {
                            *p.borrow_mut() = Some(PanelAction::OpenPanel(Panel::Mods { online: false, selected: Some(sid.clone()) }));
                            repose_core::request_frame();
                        }))
                        .child(Text("Details".to_string()).font_family("Fira Sans").size(14.sp()).color(MUTED).single_line()),
                    );
                }
            }
        }
        if let Some(queue) = data.mods.as_ref().and_then(|m| m.get("queue")).and_then(|q| q.as_array()) {
            if !queue.is_empty() {
                rows.push(section_title("Downloads"));
                for item in queue {
                    let key = item.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let state = item.get("state").and_then(|v| v.as_i64()).unwrap_or(0);
                    let completed = item.get("completed").and_then(|v| v.as_u64()).unwrap_or(0);
                    let total = item.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
                    let state_label = match state {
                        1 => format!("Downloading {} / {}", completed, total),
                        2 => "Paused".to_string(),
                        3 => "Retrying".to_string(),
                        4 => "Verifying…".to_string(),
                        5 => "Installing…".to_string(),
                        6 => "Installed".to_string(),
                        7 => "Install failed".to_string(),
                        8 => "Failed".to_string(),
                        0 => "Queued".to_string(),
                        _ => "Canceled".to_string(),
                    };
                    let queue_action = match state {
                        2 => 1,
                        7 | 8 => 2,
                        1 | 0 => 0,
                        _ => 3,
                    };
                    rows.push(row_button(format!("{name}: {state_label}"), "".into(), false, &data.pending, PanelAction::QueueAction(key, queue_action)));
                }
            }
        }
    } else {
        rows.push(
            Box(Modifier::new().fill_max_width().height(48.dp()).clip_rounded(8.dp()).background(ROW_BG).padding(8.dp()))
            .child(BasicTextField(data.search_input.clone(), Modifier::new().fill_max_size(), "Search mods", TextFieldConfig::default())),
        );
        rows.push(row_button("Refresh catalog".into(), "".into(), false, &data.pending, PanelAction::CatalogFetch));
        let sort_names = ["Featured", "Downloads", "Endorsements", "Updated", "Newest", "Name"];
        let sort_label = sort_names.get(data.catalog.sort.max(0) as usize).copied().unwrap_or("Featured");
        rows.push(row_button("Sort by".into(), sort_label.into(), false, &data.pending, PanelAction::SetSetting("__catalogSortCycle".into(), json!(true))));
        let category_label = if data.catalog.category.is_empty() {
            "All".to_string()
        } else {
            data.catalog
                .page
                .as_ref()
                .and_then(|page| page.get("categories"))
                .and_then(|cats| cats.as_array())
                .and_then(|cats| cats.iter().find(|cat| cat.get("slug").and_then(|v| v.as_str()) == Some(data.catalog.category.as_str())))
                .and_then(|cat| cat.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(&data.catalog.category)
                .to_string()
        };
        rows.push(row_button("Category".into(), category_label, false, &data.pending, PanelAction::SetSetting("__catalogCategoryCycle".into(), json!(true))));
        let page_count = data
            .catalog
            .page
            .as_ref()
            .and_then(|page| page.get("pageCount"))
            .and_then(|v| v.as_i64())
            .unwrap_or(1);
        rows.push(row_button(
            "Page".into(),
            format!("{} / {}", data.catalog.page_num.max(1), page_count.max(1)),
            false,
            &data.pending,
            PanelAction::SetSetting("__catalogPageNext".into(), json!(true)),
        ));
        match data.catalog.state.as_str() {
            "loading" => rows.push(section_title("Loading catalog…")),
            "error" => rows.push(section_title(&format!("Catalog error: {}", data.catalog.error))),
            "ready" => {
                if let Some(page) = &data.catalog.page {
                    if let Some(mods) = page.get("mods").and_then(|m| m.as_array()) {
                        for entry in mods {
                            let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let version = entry.get("version").and_then(|v| v.as_str()).unwrap_or("");
                            let downloads = entry.get("downloads").and_then(|v| v.as_u64()).unwrap_or(0);
                            rows.push(row_button(
                                format!("{name} v{version}"),
                                format!("{downloads} downloads"),
                                false,
                                &data.pending,
                                PanelAction::CatalogDetail(id),
                            ));
                        }
                    }
                }
            }
            _ => rows.push(section_title("Catalog not loaded yet.")),
        }
        if let Some(detail) = &data.catalog.detail {
            rows.push(section_title(detail.get("name").and_then(|v| v.as_str()).unwrap_or("")));
            let desc = detail.get("description").and_then(|v| v.as_str()).unwrap_or("");
            if !desc.is_empty() {
                rows.push(Text(desc.to_string()).font_family("Fira Sans").size(15.sp()).color(TEXT).modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 0.dp(), bottom: 4.dp() })));
            }
            rows.push(row_button("Install".into(), "".into(), false, &data.pending, PanelAction::CatalogInstall));
        }
    }
    tabbed_box("Mods", data, tab_row, rows)
}

fn saves_view(data: &PanelData, save_name: &str, backups_open: bool) -> View {
    let mut rows = vec![];
    let snapshot = data.saves.as_ref();
    let needs_disc = snapshot.and_then(|s| s.get("needsDisc")).and_then(|v| v.as_bool()).unwrap_or(false);
    if needs_disc {
        rows.push(section_title("A disc must be configured before managing saves."));
    }
    if let Some(saves) = snapshot.and_then(|s| s.get("saves")).and_then(|v| v.as_array()) {
        for entry in saves {
            let name = entry.get("saveName").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let present = entry.get("present").and_then(|v| v.as_bool()).unwrap_or(false);
            let active = name == save_name;
            rows.push(row_button(
                format!("{label}{}", if active { "  ●" } else { "" }),
                if present { "Save present".into() } else { "No save file".into() },
                false,
                &data.pending,
                PanelAction::OpenPanel(Panel::Saves { save_name: name.clone(), backups_open: false }),
            ));
            if active {
                rows.push(row_button("Export…".into(), "".into(), !present, &data.pending, PanelAction::SaveExport(name.clone())));
                rows.push(row_button("Import…".into(), "".into(), false, &data.pending, PanelAction::SaveImport(name.clone())));
                rows.push(row_button("Create Backup".into(), "".into(), !present, &data.pending, PanelAction::SaveBackupCreate(name.clone())));
                rows.push(row_button(if backups_open { "Hide Backups" } else { "View Backups" }.into(), "".into(), false, &data.pending, PanelAction::OpenPanel(Panel::Saves { save_name: name.clone(), backups_open: !backups_open })));
                rows.push(row_button("Delete Save".into(), "".into(), !present, &data.pending, PanelAction::SaveDelete(name.clone())));
                if let Some(mods) = entry.get("mods").and_then(|m| m.as_array()) {
                    for m in mods {
                        let mid = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        rows.push(Text(format!("Mod data: {mid}").to_string()).font_family("Fira Sans").size(14.sp()).color(MUTED).single_line());
                    }
                }
            }
        }
    }
    if backups_open {
        rows.push(section_title("Backups"));
        if let Some(backups) = data.save_backups.as_ref().and_then(|b| b.get("backups")).and_then(|b| b.as_array()) {
            for backup in backups {
                let path = backup.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let bname = backup.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                rows.push(row_button(format!("Restore {bname}"), "".into(), false, &data.pending, PanelAction::SaveBackupRestore(save_name.to_string(), path.clone())));
                rows.push(row_button(format!("Delete {bname}"), "".into(), false, &data.pending, PanelAction::SaveBackupDelete(path.clone())));
            }
        }
    }
    window_box("Saves", data, scroll_column(data, rows))
}

fn logs_view(data: &PanelData) -> View {
    let filter = data.log_filter.borrow().text.clone();
    let mut rows = vec![
        row_button("Clear Log".into(), "".into(), false, &data.pending, PanelAction::LogsClear),
        Box(Modifier::new().fill_max_width().height(44.dp()).clip_rounded(8.dp()).background(ROW_BG).padding(8.dp()))
        .child(BasicTextField(data.log_filter.clone(), Modifier::new().fill_max_size(), "Filter by mod or text", TextFieldConfig::default())),
    ];
    let level_names = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"];
    for line in &data.logs {
        let msg = line.get("message").and_then(|v| v.as_str()).unwrap_or("");
        let module = line.get("mod").and_then(|v| v.as_str()).unwrap_or("");
        if !filter.is_empty() && !module.to_lowercase().contains(&filter.to_lowercase()) && !msg.to_lowercase().contains(&filter.to_lowercase()) {
            continue;
        }
        let level = line.get("level").and_then(|v| v.as_i64()).unwrap_or(2) as usize;
        let level_name = level_names.get(level).copied().unwrap_or("INFO");
        rows.push(
            Text(format!("[{level_name}] {module}: {msg}"))
                .font_family("Fira Sans")
                .size(14.sp())
                .color(TEXT)
                .modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 10.dp(), right: 10.dp(), top: 2.dp(), bottom: 2.dp() })),
        );
    }
    window_box("Logs", data, scroll_column(data, rows))
}

fn console_view(data: &PanelData) -> View {
    let mut rows = vec![];
    for line in &data.console_lines {
        rows.push(
            Text(line.clone())
                .font_family("Fira Sans")
                .size(15.sp())
                .color(TEXT)
                .modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 10.dp(), top: 1.dp(), bottom: 1.dp(), right: 10.dp() })),
        );
    }
    rows.push(
        Row(Modifier::new().fill_max_width().gap(8.dp())).child(vec![
            Box(Modifier::new().weight(1.0).height(44.dp()).clip_rounded(8.dp()).background(ROW_BG).padding(8.dp()))
            .child(BasicTextField(data.console_input.clone(), Modifier::new().fill_max_size(), "Command", TextFieldConfig::default())),
            Box(Modifier::new().width(90.dp()).height(44.dp()).clip_rounded(8.dp()).background(ACCENT).content_alignment(Alignment::Center)
                .on_click({
                    let pending = data.pending.clone();
                    let input = data.console_input.clone();
                    move || {
                        let text = input.borrow().text.clone();
                        *pending.borrow_mut() = Some(PanelAction::ConsoleExec(text));
                        repose_core::request_frame();
                    }
                }))
            .child(Text("Run".to_string()).font_family("Fira Sans Condensed").size(18.sp()).color(BLACK).single_line()),
        ]),
    );
    window_box("Command Console", data, scroll_column(data, rows))
}

fn tuner_view(data: &PanelData) -> View {
    let mut rows = vec![];
    let defs: [(&str, &str, Kind); 7] = [
        ("game.internalResolutionScale", "Internal Resolution", Kind::Int { min: 0, max: 12, step: 1 }),
        ("game.shadowResolutionMultiplier", "Shadow Resolution", Kind::Int { min: 1, max: 8, step: 1 }),
        ("game.resampler", "Output Resampling", Kind::Enum(RESAMPLER_LABELS)),
        ("game.bloomMode", "Bloom", Kind::Enum(BLOOM_LABELS)),
        ("game.bloomMultiplier", "Bloom Brightness", Kind::Percent { min: 0, max: 100, step: 10 }),
        ("game.depthOfFieldMode", "Depth of Field", Kind::Enum(BLOOM_LABELS)),
        ("game.enableTextureReplacements", "Enable Texture Replacements", Kind::Bool),
    ];
    for (key, label, kind) in defs {
        let row = Row { key, label, kind, disabled: Disabled::None };
        rows.push(setting_row_view(data, &row));
    }
    window_box("Graphics Tuner", data, scroll_column(data, rows))
}

fn warp_view(data: &PanelData, region_idx: usize, map_idx: usize, room_idx: usize, point_idx: usize, layer: i32, internal: bool) -> View {
    let mut rows = vec![];
    let stages = data.warp.as_ref();
    let regions = stages.and_then(|s| s.as_array());
    rows.push(row_button("Show internal names".into(), if internal { "On" } else { "Off" }.into(), false, &data.pending, PanelAction::SetSetting("__warpInternal".into(), json!(true))));
    if let Some(regions) = regions {
        for (ri, region) in regions.iter().enumerate() {
            let rname = region.get("name").and_then(|v| v.as_str()).unwrap_or("");
            rows.push(section_title(rname));
            if let Some(maps) = region.get("maps").and_then(|m| m.as_array()) {
                for (mi, map) in maps.iter().enumerate() {
                    let label_key = if internal { "labelInternal" } else { "label" };
                    let label = map.get(label_key).and_then(|v| v.as_str()).unwrap_or("");
                    let selected = ri == region_idx && mi == map_idx;
                    rows.push(row_button(
                        format!("{}{}", label, if selected { "  ●" } else { "" }),
                        "".into(),
                        false,
                        &data.pending,
                        PanelAction::OpenPanel(Panel::Warp { region: ri, map: mi, room: 0, point: 0, layer, internal }),
                    ));
                    if selected {
                        if let Some(rooms) = map.get("rooms").and_then(|r| r.as_array()) {
                            for (room_i, room) in rooms.iter().enumerate() {
                                let room_no = room.get("roomNo").and_then(|v| v.as_i64()).unwrap_or(0);
                                let points = room.get("points").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                                let room_selected = room_i == room_idx;
                                rows.push(row_button(
                                    format!("Room {room_no}"),
                                    format!("{} points", points.len()),
                                    false,
                                    &data.pending,
                                    PanelAction::OpenPanel(Panel::Warp { region: ri, map: mi, room: room_i, point: point_idx, layer, internal }),
                                ));
                                if room_selected {
                                    for (pi, point) in points.iter().enumerate() {
                                        let pv = point.as_i64().unwrap_or(0);
                                        rows.push(row_button(
                                            format!("Point {pv}"),
                                            if pi == point_idx { "●".into() } else { "".into() },
                                            false,
                                            &data.pending,
                                            PanelAction::OpenPanel(Panel::Warp { region: ri, map: mi, room: room_i, point: pi, layer, internal }),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    rows.push(Text(format!("Layer: {layer}")).font_family("Fira Sans Condensed").size(17.sp()).color(TEXT).single_line());
    rows.push(
        Row(Modifier::new().gap(8.dp())).child(vec![
            Box(Modifier::new().width(70.dp()).height(44.dp()).clip_rounded(8.dp()).background(ROW_BG).content_alignment(Alignment::Center)
                .on_click({ let p = data.pending.clone(); move || { *p.borrow_mut() = Some(PanelAction::SetSetting("__warpLayerDown".into(), json!(true))); repose_core::request_frame(); } }))
            .child(Text("−".to_string()).font_family("Fira Sans").size(22.sp()).color(WHITE).single_line()),
            Box(Modifier::new().width(70.dp()).height(44.dp()).clip_rounded(8.dp()).background(ROW_BG).content_alignment(Alignment::Center)
                .on_click({ let p = data.pending.clone(); move || { *p.borrow_mut() = Some(PanelAction::SetSetting("__warpLayerUp".into(), json!(true))); repose_core::request_frame(); } }))
            .child(Text("+".to_string()).font_family("Fira Sans").size(22.sp()).color(WHITE).single_line()),
        ]),
    );
    rows.push(row_button("Warp".into(), "".into(), false, &data.pending, PanelAction::WarpGo));
    window_box("Warp", data, scroll_column(data, rows))
}

fn controller_view(data: &PanelData, port: usize, capturing: Option<usize>) -> View {
    let mut rows = vec![];
    for p in 0..4 {
        let pending = data.pending.clone();
        rows.push(
            Box(Modifier::new().clip_rounded(8.dp()).background(if p == port { ACCENT } else { ROW_BG }).padding_values(repose_core::PaddingValues { left: 12.dp(), right: 12.dp(), top: 4.dp(), bottom: 4.dp() })
                .on_click(move || { *pending.borrow_mut() = Some(PanelAction::OpenPanel(Panel::Controller { port: p, capturing: None })); repose_core::request_frame(); }))
            .child(Text(format!("Port {}", p + 1)).font_family("Fira Sans Condensed").size(17.sp()).color(if p == port { BLACK } else { TEXT }).single_line()),
        );
    }
    let port_row = Row(Modifier::new().gap(8.dp())).child(rows.clone());
    rows.clear();
    rows.push(port_row);
    if let Some(binds) = data.binds.as_ref().and_then(|b| b.as_array()) {
        for (action_idx, action) in binds.iter().enumerate() {
            let name = action.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = action
                .get("ports")
                .and_then(|p| p.as_array())
                .and_then(|ports| ports.get(port))
                .and_then(|v| v.as_i64())
                .unwrap_or(-1);
            let is_capturing = capturing == Some(action_idx);
            let button_names = [
                "A (South)", "B (East)", "X (West)", "Y (North)", "Select", "Guide",
                "Start", "Left Stick", "Right Stick", "L", "R", "D-Pad Up",
                "D-Pad Down", "D-Pad Left", "D-Pad Right",
            ];
            rows.push(row_button(
                name.to_string(),
                if is_capturing {
                    "Press a button…".to_string()
                } else if value < 0 {
                    "Unbound".to_string()
                } else {
                    button_names
                        .get(value as usize)
                        .map(|name| name.to_string())
                        .unwrap_or_else(|| format!("Button {value}"))
                },
                false,
                &data.pending,
                PanelAction::BindCaptureStart(action_idx),
            ));
        }
    }
    rows.push(row_button("Clear Port".into(), "".into(), false, &data.pending, PanelAction::BindClearPort(port)));
    window_box("Controller Config", data, scroll_column(data, rows))
}

fn achievements_view(data: &PanelData) -> View {
    let mut rows = vec![row_button("Clear All".into(), "".into(), false, &data.pending, PanelAction::AchievementsClearAll)];
    let cats = ["Challenge", "Collection", "Minigame", "Misc", "Glitched"];
    if let Some(items) = data.achievements.as_ref().and_then(|a| a.as_array()) {
        for item in items {
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let desc = item.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let unlocked = item.get("unlocked").and_then(|v| v.as_bool()).unwrap_or(false);
            let category = item.get("category").and_then(|v| v.as_i64()).unwrap_or(0) as usize;
            let progress = item.get("progress").and_then(|v| v.as_i64()).unwrap_or(0);
            let goal = item.get("goal").and_then(|v| v.as_i64()).unwrap_or(0);
            let is_counter = item.get("isCounter").and_then(|v| v.as_bool()).unwrap_or(false);
            let value = if unlocked {
                "Unlocked".to_string()
            } else if is_counter {
                format!("{progress} / {goal}")
            } else {
                "Locked".to_string()
            };
            rows.push(row_button(
                format!("{name} ({})", cats.get(category).copied().unwrap_or("Misc")),
                value,
                false,
                &data.pending,
                PanelAction::AchievementClear(item.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string()),
            ));
            if !desc.is_empty() {
                rows.push(Text(desc).font_family("Fira Sans").size(14.sp()).color(MUTED).modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 0.dp(), bottom: 4.dp() })));
            }
        }
    }
    window_box("Achievements", data, scroll_column(data, rows))
}

fn editor_dev_view(data: &PanelData, tab: usize, picking: &Option<String>) -> View {
    let snap = data.editor.as_ref();
    let tabs = ["Player Status", "Location", "Inventory", "Collection", "Minigame", "Config"];
    let mut tab_row = vec![];
    for (i, name) in tabs.iter().enumerate() {
        let pending = data.pending.clone();
        tab_row.push(
            Box(Modifier::new().clip_rounded(8.dp()).background(if i == tab { ACCENT } else { ROW_BG }).padding_values(repose_core::PaddingValues { left: 12.dp(), right: 12.dp(), top: 4.dp(), bottom: 4.dp() })
                .on_click(move || { *pending.borrow_mut() = Some(PanelAction::SetSetting(format!("__editorTab{i}"), json!(true))); repose_core::request_frame(); }))
            .child(Text(name.to_string()).font_family("Fira Sans Condensed").size(17.sp()).color(if i == tab { BLACK } else { TEXT }).single_line()),
        );
    }
    let tab_row_view = Row(Modifier::new().gap(8.dp())).child(tab_row);
    let mut rows = vec![];
    if snap.is_none() || snap.and_then(|s| s.get("available")).and_then(|v| v.as_bool()) != Some(true) {
        rows.push(section_title("No save data loaded."));
        return tabbed_box("Editor", data, tab_row_view.clone(), rows);
    }
    let snap = snap.unwrap();
    if let Some(pick_key) = picking {
        rows.push(row_button("‹ Back".into(), "".into(), false, &data.pending, PanelAction::SetSetting("__editorPickBack".into(), json!(true))));
        if pick_key == "obtained" {
            rows.push(row_button("Select All".into(), "".into(), false, &data.pending, PanelAction::EditorItemsAll(true)));
            rows.push(row_button("Clear None".into(), "".into(), false, &data.pending, PanelAction::EditorItemsAll(false)));
            if let Some(items) = snap.get("allItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let owned = item.get("owned").and_then(|v| v.as_bool()).unwrap_or(false);
                    rows.push(row_button(name, if owned { "Owned" } else { "" }.into(), false, &data.pending, PanelAction::EditorItemBit(id as i32, !owned)));
                }
            }
        } else if ["equipX", "equipY", "comboX", "comboY", "clothes", "sword", "shield", "scent"].contains(&pick_key.as_str()) {
            if let Some(items) = snap.get("equipItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, "".into(), false, &data.pending, PanelAction::EditorSetNumber(pick_key.clone(), id)));
                }
            }
        } else if pick_key.starts_with("slot") {
            let slot: usize = pick_key[4..].parse().unwrap_or(0);
            rows.push(row_button("Default".into(), "".into(), false, &data.pending, PanelAction::EditorSetNumber(format!("slotDefault{slot}"), 0)));
            if let Some(items) = snap.get("equipItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, "".into(), false, &data.pending, PanelAction::EditorSetNumber(pick_key.clone(), id)));
                }
            }
        } else if pick_key.starts_with("text:") {
            let key = pick_key[5..].to_string();
            let state_field = data.editor_text.clone();
            rows.push(
                Row(Modifier::new().fill_max_width().gap(8.dp())).child(vec![
                    Box(Modifier::new().weight(1.0).height(44.dp()).clip_rounded(8.dp()).background(ROW_BG).padding(8.dp()))
                    .child(BasicTextField(state_field.clone(), Modifier::new().fill_max_size(), "Text", TextFieldConfig::default())),
                    Box(Modifier::new().width(80.dp()).height(44.dp()).clip_rounded(8.dp()).background(ACCENT).content_alignment(Alignment::Center)
                        .on_click({
                            let pending = data.pending.clone();
                            let key = key.clone();
                            move || {
                                let text = state_field.borrow().text.clone();
                                *pending.borrow_mut() = Some(PanelAction::EditorSetString(key.clone(), text));
                                repose_core::request_frame();
                            }
                        }))
                    .child(Text("Set".to_string()).font_family("Fira Sans Condensed").size(18.sp()).color(BLACK).single_line()),
                ]),
            );
        } else if pick_key == "group:poe" {
            rows.push(row_button("All 60".into(), "".into(), false, &data.pending, PanelAction::EditorSetNumber("poeSouls".into(), 60)));
            rows.push(row_button("Clear".into(), "".into(), false, &data.pending, PanelAction::EditorSetNumber("poeSouls".into(), 0)));
            let current = snap.get("poeSouls").and_then(|v| v.as_i64()).unwrap_or(0);
            rows.push(row_button("Collected".into(), format!("{current}"), false, &data.pending, PanelAction::EditorSetNumber("poeSouls".into(), (current + 1).min(60))));
        } else if pick_key == "group:maxlife" {
            rows.push(row_button("3 Hearts".into(), "".into(), false, &data.pending, PanelAction::EditorSetNumber("maxLifePreset3".into(), 0)));
            rows.push(row_button("20 Hearts".into(), "".into(), false, &data.pending, PanelAction::EditorSetNumber("maxLifePreset20".into(), 0)));
            let current = snap.get("maxLife").and_then(|v| v.as_i64()).unwrap_or(15);
            for delta in [-5i64, -1, 1, 5] {
                let label = format!("Max Life {current} ({:+})", delta);
                rows.push(row_button(label, "".into(), false, &data.pending, PanelAction::EditorSetNumber("maxLifeHearts".into(), (current + delta).clamp(15, 100))));
            }
        } else if pick_key.starts_with("bug") {
            let species: i32 = pick_key[3..].parse().unwrap_or(0);
            if let Some(bug) = snap.get("bugs").and_then(|v| v.as_array()).and_then(|a| a.get(species as usize)) {
                let name = bug.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                rows.push(section_title(&name));
                rows.push(section_title("Owned"));
                let male_owned = bug.get("maleOwned").and_then(|v| v.as_bool()).unwrap_or(false);
                let female_owned = bug.get("femaleOwned").and_then(|v| v.as_bool()).unwrap_or(false);
                let male_given = bug.get("maleGiven").and_then(|v| v.as_bool()).unwrap_or(false);
                let female_given = bug.get("femaleGiven").and_then(|v| v.as_bool()).unwrap_or(false);
                rows.push(row_button(format!("Male {name}"), if male_owned { "Owned" } else { "" }.into(), false, &data.pending, PanelAction::EditorBugToggle(species, 0, !male_owned)));
                rows.push(row_button(format!("Female {name}"), if female_owned { "Owned" } else { "" }.into(), false, &data.pending, PanelAction::EditorBugToggle(species, 1, !female_owned)));
                rows.push(section_title("Given to Agitha"));
                rows.push(row_button(format!("Male {name}"), if male_given { "Given" } else { "" }.into(), false, &data.pending, PanelAction::EditorBugToggle(species, 2, !male_given)));
                rows.push(row_button(format!("Female {name}"), if female_given { "Given" } else { "" }.into(), false, &data.pending, PanelAction::EditorBugToggle(species, 3, !female_given)));
            }
        } else if pick_key.starts_with("fish") {
            let species: usize = pick_key[4..].parse().unwrap_or(0);
            if let Some(fish) = snap.get("fish").and_then(|v| v.as_array()).and_then(|a| a.get(species)) {
                let name = fish.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                rows.push(section_title(&name));
                let caught = fish.get("caught").and_then(|v| v.as_i64()).unwrap_or(0);
                let biggest = fish.get("biggest").and_then(|v| v.as_i64()).unwrap_or(0);
                rows.push(row_button("Caught".into(), format!("{caught}"), false, &data.pending, PanelAction::EditorSetNumber(format!("fishCaught{species}"), (caught + 1).min(999))));
                rows.push(row_button("Biggest (cm)".into(), format!("{biggest}"), false, &data.pending, PanelAction::EditorSetNumber(format!("fishBiggest{species}"), (biggest + 1).min(255))));
            }
        } else if pick_key.starts_with("group:") {
            let group = &pick_key[6..];
            rows.push(row_button("Select All".into(), "".into(), false, &data.pending, PanelAction::SetSetting(format!("__editorGroupAll:{group}"), json!(true))));
            rows.push(row_button("Select None".into(), "".into(), false, &data.pending, PanelAction::SetSetting(format!("__editorGroupNone:{group}"), json!(true))));
            let entries: Vec<(String, bool)> = match group {
                "swords" => snap.get("swords").and_then(|v| v.as_array()).map(|a| a.iter().map(|e| (e.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(), e.get("owned").and_then(|x| x.as_bool()).unwrap_or(false))).collect()).unwrap_or_default(),
                "shields" => snap.get("shields").and_then(|v| v.as_array()).map(|a| a.iter().map(|e| (e.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(), e.get("owned").and_then(|x| x.as_bool()).unwrap_or(false))).collect()).unwrap_or_default(),
                "clothing" => ["Ordon Clothes", "Hero's Clothes", "Zora Armor", "Magic Armor"].iter().enumerate().map(|(i, n)| (n.to_string(), snap.get("clothingOwned").and_then(|v| v.as_array()).and_then(|a| a.get(i)).and_then(|v| v.as_bool()).unwrap_or(false))).collect(),
                "fused" => ["Forest Temple", "Goron Mines", "Lakebed Temple"].iter().enumerate().map(|(i, n)| (n.to_string(), snap.get("fusedShadows").and_then(|v| v.as_array()).and_then(|a| a.get(i)).and_then(|v| v.as_bool()).unwrap_or(false))).collect(),
                "mirrors" => ["Snowpeak Ruins", "Temple of Time", "City in the Sky"].iter().enumerate().map(|(i, n)| (n.to_string(), snap.get("mirrorShards").and_then(|v| v.as_array()).and_then(|a| a.get(i)).and_then(|v| v.as_bool()).unwrap_or(false))).collect(),
                "skills" => ["Ending Blow", "Shield Attack", "Back Slice", "Helm Splitter", "Mortal Draw", "Jump Strike", "Great Spin"].iter().enumerate().map(|(i, n)| (n.to_string(), snap.get("hiddenSkills").and_then(|v| v.as_array()).and_then(|a| a.get(i)).and_then(|v| v.as_bool()).unwrap_or(false))).collect(),
                "letters" => ["Renado", "Ooccoo 1", "Ooccoo 2", "The Postman", "Kakariko Goods", "Barnes 1", "Barnes 2", "Barnes Bombs", "Malo Mart", "Telma", "Purlo", "From Jr.", "Princess Agitha", "Lanayru Tourism", "Shad", "Yeta"].iter().enumerate().map(|(i, n)| (n.to_string(), snap.get("letters").and_then(|v| v.as_array()).and_then(|a| a.get(i)).and_then(|v| v.as_bool()).unwrap_or(false))).collect(),
                _ => Vec::new(),
            };
            for (i, (name, owned)) in entries.iter().enumerate() {
                let bridge_index = if group == "mirrors" { i as i32 + 1 } else { i as i32 };
                rows.push(row_button(name.clone(), if *owned { "Owned" } else { "" }.into(), false, &data.pending, PanelAction::EditorToggleGroup(group.to_string(), bridge_index, !owned)));
            }
        }
        return tabbed_box("Editor", data, tab_row_view.clone(), rows);
    }
    let num_row = |rows: &mut Vec<View>, data: &PanelData, label: &str, key: &str, value: i64, min: i64, max: i64| {
        rows.push(
            Row(Modifier::new().fill_max_width().gap(8.dp())).child(vec![
                Text(label.to_string()).font_family("Fira Sans Condensed").size(18.sp()).color(TEXT).single_line().modifier(Modifier::new().weight(1.0)),
                Box(Modifier::new().width(44.dp()).height(40.dp()).clip_rounded(8.dp()).background(ROW_BG).content_alignment(Alignment::Center)
                    .on_click({ let p = data.pending.clone(); let k = key.to_string(); move || { *p.borrow_mut() = Some(PanelAction::EditorSetNumber(k.clone(), (value - 1).max(min))); repose_core::request_frame(); } }))
                .child(Text("−".to_string()).font_family("Fira Sans").size(20.sp()).color(WHITE).single_line()),
                Text(format!("{value}")).font_family("Fira Sans Condensed").size(18.sp()).color(ACCENT).single_line(),
                Box(Modifier::new().width(44.dp()).height(40.dp()).clip_rounded(8.dp()).background(ROW_BG).content_alignment(Alignment::Center)
                    .on_click({ let p = data.pending.clone(); let k = key.to_string(); move || { *p.borrow_mut() = Some(PanelAction::EditorSetNumber(k.clone(), (value + 1).min(max))); repose_core::request_frame(); } }))
                .child(Text("+".to_string()).font_family("Fira Sans").size(20.sp()).color(WHITE).single_line()),
            ]),
        );
    };
    let geti = |key: &str| snap.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
    match tab {
        0 => {
            rows.push(section_title("Player"));
            rows.push(row_button("Player Name".into(), snap.get("playerName").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, &data.pending, PanelAction::SetSetting("__editorPick:text:playerName".into(), json!(true))));
            rows.push(row_button("Horse Name".into(), snap.get("horseName").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, &data.pending, PanelAction::SetSetting("__editorPick:text:horseName".into(), json!(true))));
            num_row(&mut rows, data, "Max Health", "maxLife", geti("maxLife"), 0, 65535);
            num_row(&mut rows, data, "Health", "life", geti("life"), 0, 65535);
            num_row(&mut rows, data, "Rupees", "rupees", geti("rupees"), 0, geti("rupeeMax"));
            num_row(&mut rows, data, "Max Oil", "maxOil", geti("maxOil"), 0, 65535);
            num_row(&mut rows, data, "Oil", "oil", geti("oil"), 0, 65535);
            rows.push(section_title("Equipment"));
            for (key, label) in [("equipX", "Equip X"), ("equipY", "Equip Y"), ("comboX", "Combo Equip X"), ("comboY", "Combo Equip Y")] {
                let id = geti(key);
                let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                rows.push(row_button(label.into(), name, false, &data.pending, PanelAction::SetSetting(format!("__editorPick:{key}"), json!(true))));
            }
            for (key, label) in [("clothes", "Clothes"), ("sword", "Sword"), ("shield", "Shield"), ("scent", "Scent")] {
                let id = geti(key);
                let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                rows.push(row_button(label.into(), name, false, &data.pending, PanelAction::SetSetting(format!("__editorPick:{key}"), json!(true))));
            }
            let wallet_names = ["Normal", "Big", "Giant"];
            rows.push(row_button("Wallet Size".into(), wallet_names.get(geti("wallet") as usize).copied().unwrap_or("?").into(), false, &data.pending, PanelAction::EditorSetNumber("wallet".into(), (geti("wallet") + 1) % 3)));
            let form_names = ["Human", "Wolf"];
            rows.push(row_button("Form".into(), form_names.get(geti("form") as usize).copied().unwrap_or("?").into(), false, &data.pending, PanelAction::EditorSetNumber("form".into(), 1 - geti("form"))));
            rows.push(section_title("World"));
            num_row(&mut rows, data, "Day", "day", geti("day"), 0, 65535);
            num_row(&mut rows, data, "Hour", "hour", geti("hour"), 0, 23);
            num_row(&mut rows, data, "Minute", "minute", geti("minute"), 0, 59);
            num_row(&mut rows, data, "Transform Level", "transformLevel", geti("transformLevel"), 0, 4);
            num_row(&mut rows, data, "Twilight Clear Level", "twilightClear", geti("twilightClear"), 0, 3);
        }
        1 => {
            rows.push(section_title("Save Location"));
            rows.push(row_button("Stage".into(), snap.get("stageLabel").and_then(|v| v.as_str()).unwrap_or("").to_string(), true, &data.pending, PanelAction::ClosePanel));
            num_row(&mut rows, data, "Room", "roomNo", geti("roomNo"), -128, 127);
            num_row(&mut rows, data, "Spawn ID", "spawnId", geti("spawnId"), 0, 255);
            rows.push(section_title("Horse Location"));
            rows.push(row_button("Horse Position".into(), snap.get("horsePos").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, &data.pending, PanelAction::SetSetting("__editorPick:text:horsePos".into(), json!(true))));
            num_row(&mut rows, data, "Horse Angle", "horseAngle", geti("horseAngle"), -32768, 32767);
            rows.push(row_button("Horse Stage".into(), snap.get("horseStageLabel").and_then(|v| v.as_str()).unwrap_or("").to_string(), true, &data.pending, PanelAction::ClosePanel));
            num_row(&mut rows, data, "Horse Room", "horseRoom", geti("horseRoom"), -128, 127);
            num_row(&mut rows, data, "Horse Spawn ID", "horseSpawn", geti("horseSpawn"), 0, 255);
        }
        2 => {
            rows.push(section_title("Item Wheel"));
            rows.push(row_button("Default All".into(), "".into(), false, &data.pending, PanelAction::SetSetting("__editorDefaultSlots".into(), json!(true))));
            rows.push(row_button("Clear All".into(), "".into(), false, &data.pending, PanelAction::SetSetting("__editorClearSlots".into(), json!(true))));
            if let Some(slots) = snap.get("slots").and_then(|v| v.as_array()) {
                for (slot, id) in slots.iter().enumerate() {
                    let item_id = id.as_i64().unwrap_or(0);
                    let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(item_id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                    rows.push(row_button(format!("Slot {slot:02}"), name, false, &data.pending, PanelAction::SetSetting(format!("__editorPick:slot{slot}"), json!(true))));
                }
            }
            rows.push(section_title("Amounts"));
            num_row(&mut rows, data, "Arrows Amount", "arrows", geti("arrows"), 0, 255);
            num_row(&mut rows, data, "Slingshot Amount", "pachinko", geti("pachinko"), 0, 255);
            for bag in 0..3 {
                let v = snap.get("bombBags").and_then(|x| x.as_array()).and_then(|a| a.get(bag)).and_then(|x| x.as_i64()).unwrap_or(0);
                num_row(&mut rows, data, &format!("Bomb Bag {} Amount", bag + 1), &format!("bombBag{bag}"), v, 0, 255);
            }
            for bottle in 0..4 {
                let v = snap.get("bottles").and_then(|x| x.as_array()).and_then(|a| a.get(bottle)).and_then(|x| x.as_i64()).unwrap_or(0);
                num_row(&mut rows, data, &format!("Bottle {} Amount", bottle + 1), &format!("bottle{bottle}"), v, 0, 255);
            }
            rows.push(section_title("Capacities"));
            num_row(&mut rows, data, "Arrows Max", "capArrows", geti("capArrows"), 0, 255);
            num_row(&mut rows, data, "Normal Bombs Max", "capNormalBombs", geti("capNormalBombs"), 0, 255);
            num_row(&mut rows, data, "Water Bombs Max", "capWaterBombs", geti("capWaterBombs"), 0, 255);
            num_row(&mut rows, data, "Bomblings Max", "capBomblings", geti("capBomblings"), 0, 255);
            rows.push(section_title("Flags"));
            rows.push(row_button("Obtained Items".into(), "Edit".into(), false, &data.pending, PanelAction::SetSetting("__editorPick:obtained".into(), json!(true))));
        }
        3 => {
            rows.push(section_title("Equipment"));
            for group in ["swords", "shields"] {
                let owned = snap.get(group).and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.get("owned").and_then(|x| x.as_bool()).unwrap_or(false)).count()).unwrap_or(0);
                let total = snap.get(group).and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                rows.push(row_button(group.to_string(), format!("{owned} / {total}"), false, &data.pending, PanelAction::SetSetting(format!("__editorPick:group:{group}"), json!(true))));
            }
            let clothing_owned = snap.get("clothingOwned").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Clothing".into(), format!("{clothing_owned} / 4"), false, &data.pending, PanelAction::SetSetting("__editorPick:group:clothing".into(), json!(true))));
            rows.push(section_title("Key Items"));
            let fused_owned = snap.get("fusedShadows").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Fused Shadows".into(), format!("{fused_owned} / 3"), false, &data.pending, PanelAction::SetSetting("__editorPick:group:fused".into(), json!(true))));
            let mirror_owned = snap.get("mirrorShards").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Mirror Shards".into(), format!("{mirror_owned} / 3"), false, &data.pending, PanelAction::SetSetting("__editorPick:group:mirrors".into(), json!(true))));
            rows.push(section_title("Health & Souls"));
            rows.push(row_button("Poe Souls".into(), format!("{} / 60", geti("poeSouls")), false, &data.pending, PanelAction::SetSetting("__editorPick:group:poe".into(), json!(true))));
            rows.push(row_button("Max Life".into(), format!("{} hearts + {} pieces", geti("maxLife") / 5, geti("maxLife") % 5), false, &data.pending, PanelAction::SetSetting("__editorPick:group:maxlife".into(), json!(true))));
            rows.push(section_title("Golden Bugs"));
            if let Some(bugs) = snap.get("bugs").and_then(|v| v.as_array()) {
                for (i, bug) in bugs.iter().enumerate() {
                    let name = bug.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let label = bug.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, label, false, &data.pending, PanelAction::SetSetting(format!("__editorPick:bug{i}"), json!(true))));
                }
            }
            rows.push(section_title("Skills"));
            let skill_owned = snap.get("hiddenSkills").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Hidden Skills".into(), format!("{skill_owned} / 7"), false, &data.pending, PanelAction::SetSetting("__editorPick:group:skills".into(), json!(true))));
            rows.push(section_title("Logs"));
            let letter_owned = snap.get("letters").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Postman Letters".into(), format!("{letter_owned} / 16"), false, &data.pending, PanelAction::SetSetting("__editorPick:group:letters".into(), json!(true))));
            rows.push(section_title("Fishing Log"));
            if let Some(fish) = snap.get("fish").and_then(|v| v.as_array()) {
                for (i, entry) in fish.iter().enumerate() {
                    let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, label, false, &data.pending, PanelAction::SetSetting(format!("__editorPick:fish{i}"), json!(true))));
                }
            }
        }
        4 => {
            rows.push(section_title("Records"));
            num_row(&mut rows, data, "STAR Game Time (ms)", "starMs", geti("starMs"), 0, i64::MAX);
            num_row(&mut rows, data, "Snowboard Race Time (ms)", "raceMs", geti("raceMs"), 0, i64::MAX);
            num_row(&mut rows, data, "Fruit-Pop-Flight Score", "balloonScore", geti("balloonScore"), 0, i64::MAX);
        }
        _ => {
            rows.push(section_title("Options"));
            let vib = snap.get("vibration").and_then(|v| v.as_bool()).unwrap_or(false);
            rows.push(row_button("Enable Vibration".into(), if vib { "On" } else { "Off" }.into(), false, &data.pending, PanelAction::EditorSetBool("vibration".into(), !vib)));
            let targets = ["Hold", "Switch"];
            rows.push(row_button("Target Type".into(), targets.get(geti("targetType") as usize).copied().unwrap_or("?").into(), false, &data.pending, PanelAction::EditorSetNumber("targetType".into(), (geti("targetType") + 1) % 2)));
            let sounds = ["Mono", "Stereo", "Surround"];
            rows.push(row_button("Sound".into(), sounds.get(geti("soundMode") as usize).copied().unwrap_or("?").into(), false, &data.pending, PanelAction::EditorSetNumber("soundMode".into(), (geti("soundMode") + 1) % 3)));
        }
    }
    tabbed_box("Editor", data, tab_row_view, rows)
}

pub fn panel_view(data: &PanelData) -> View {
    match &data.panel {
        Some(Panel::Settings { tab }) => settings_view(data, *tab),
        Some(Panel::Mods { online, selected }) => mods_view(data, *online, selected),
        Some(Panel::Saves { save_name, backups_open }) => saves_view(data, save_name, *backups_open),
        Some(Panel::Logs { .. }) => logs_view(data),
        Some(Panel::Console) => console_view(data),
        Some(Panel::Tuner) => tuner_view(data),
        Some(Panel::Warp { region, map, room, point, layer, internal }) => {
            warp_view(data, *region, *map, *room, *point, *layer, *internal)
        }
        Some(Panel::Controller { port, capturing }) => controller_view(data, *port, *capturing),
        Some(Panel::Achievements) => achievements_view(data),
        Some(Panel::EditorDev { tab, picking }) => editor_dev_view(data, *tab, picking),
        None => ZStack(Modifier::new().fill_max_size()).child(vec![]),
    }
}

pub fn menu_bar_view(data: &PanelData, advanced: bool, speedrun: bool, achievements_visible: bool) -> View {
    let mut tabs: Vec<(&str, PanelAction)> = vec![("Settings", Panel::Settings { tab: 0 }.into())];
    if advanced {
        tabs.push(("Warp", Panel::Warp { region: 0, map: 0, room: 0, point: 0, layer: -1, internal: false }.into()));
        tabs.push(("Editor", Panel::EditorDev { tab: 0, picking: None }.into()));
    }
    if achievements_visible {
        tabs.push(("Achievements", Panel::Achievements.into()));
    }
    tabs.push(("Mods", Panel::Mods { online: false, selected: None }.into()));
    tabs.push(("Reset", PanelAction::ResetGame));
    if speedrun {
        tabs.push(("Reset Run", PanelAction::ResetRun));
    }
    tabs.push(("Quit", PanelAction::QuitGame));
    let mut children = vec![];
    for (label, action) in tabs {
        let pending = data.pending.clone();
        children.push(
            Box(Modifier::new().clip_rounded(8.dp()).background(ROW_BG).padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 6.dp(), bottom: 6.dp() })
                .on_click(move || {
                    *pending.borrow_mut() = Some(action.clone());
                    repose_core::request_frame();
                }))
            .child(Text(label.to_string()).font_family("Fira Sans Condensed").size(19.sp()).color(TEXT).single_line()),
        );
    }
    Box(Modifier::new().fill_max_width().background(Color(0, 0, 0, 100)).padding(10.dp()))
        .child(Row(Modifier::new().gap(8.dp())).child(children))
}

pub fn toasts_view(data: &PanelData) -> View {
    let mut children = vec![];
    for toast in &data.toasts {
        children.push(
            Box(Modifier::new().width(360.dp()).clip_rounded(10.dp()).background(Color(20, 20, 20, 230)).padding(12.dp()))
            .child(
                Column(Modifier::new().gap(2.dp())).child(vec![
                    Text(toast.title.clone()).font_family("Fira Sans Condensed").size(18.sp()).color(ACCENT).single_line(),
                    Text(toast.content.clone()).font_family("Fira Sans").size(15.sp()).color(TEXT),
                ]),
            ),
        );
    }
    Box(Modifier::new().fill_max_width().padding(10.dp()).content_alignment(Alignment::TopEnd))
        .child(Column(Modifier::new().gap(8.dp())).child(children))
}

pub fn modal_view(modal: &Modal, pending: &Rc<RefCell<Option<PanelAction>>>) -> View {
    let mut buttons = vec![];
    for (label, action) in &modal.actions {
        let pending = pending.clone();
        let action = action.clone();
        buttons.push(
            Box(Modifier::new().clip_rounded(8.dp()).background(ROW_HOVER).padding_values(repose_core::PaddingValues { left: 16.dp(), right: 16.dp(), top: 8.dp(), bottom: 8.dp() })
                .on_click(move || {
                    *pending.borrow_mut() = Some(action.clone());
                    repose_core::request_frame();
                }))
            .child(Text(label.clone()).font_family("Fira Sans Condensed").size(19.sp()).color(WHITE).single_line()),
        );
    }
    Box(Modifier::new().fill_max_size().background(Color(0, 0, 0, 130)).content_alignment(Alignment::Center))
        .child(
            Box(Modifier::new().width(480.dp()).clip_rounded(14.dp()).background(POPUP_BG).padding(20.dp()))
            .child(
                Column(Modifier::new().gap(14.dp())).child(vec![
                    Text(modal.title.clone()).font_family("Fira Sans Condensed").size(24.sp()).color(ACCENT).single_line(),
                    Text(modal.body.clone()).font_family("Fira Sans").size(16.sp()).color(TEXT),
                    Row(Modifier::new().gap(10.dp())).child(buttons),
                ]),
            ),
        )
}

impl From<Panel> for PanelAction {
    fn from(panel: Panel) -> Self {
        PanelAction::OpenPanel(panel)
    }
}

pub fn sentry_available(data: &PanelData) -> bool {
    data.sentry_ok
}
