use std::cell::{Cell, RefCell};
use std::rc::Rc;

use repose_core::{
    AlignItems, Alignment, Color, FontWeight, Modifier, PaddingValues, TextAlign, UnitExt, View,
};
use repose_ui::{
    BasicTextField, Box, Column, Row, Text, TextFieldConfig, TextFieldState, TextStyle, ViewExt,
    ZStack,
};
use serde_json::{json, Value};

mod widgets;
mod options;
use widgets::*;
use options::{settings_view, tuner_view};
pub use options::language;

pub const TEXT: Color = Color(224, 219, 200, 255);
pub const WHITE: Color = Color(255, 255, 255, 255);
pub const BLACK: Color = Color(0, 0, 0, 255);
pub const ACCENT: Color = Color(194, 164, 45, 255);
pub const MUTED: Color = Color(166, 160, 155, 255);
const BORDER: Color = Color(146, 135, 91, 255);
const POPUP_BG: Color = Color(21, 22, 16, 230);
const ROW_BG: Color = Color(17, 16, 10, 51);
const ROW_HOVER: Color = Color(204, 184, 119, 51);
const ROW_PRESSED: Color = Color(204, 184, 119, 102);

#[derive(Clone, Debug)]
pub enum Panel {
    Settings { tab: usize },
    Mods { online: bool, selected: Option<String> },
    Saves { save_name: String, backups_open: bool },
    Logs { filter: String },
    Console,
    Tuner(&'static str),
    Warp { region: usize, map: usize, room: usize, point: usize, layer: i32, internal: bool },
    Controller { port: usize },
    Achievements,
    EditorDev { tab: usize, picking: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmed {
    ResetGame { prelaunch: bool },
    Quit,
    ResetRun,
    Uninstall(String),
    ClearAchievements,
    ResetLayout,
}

#[derive(Clone, Debug)]
pub enum PanelAction {
    Confirmed(Confirmed),
    ClosePanel,
    OpenPanel(Panel),
    SetSetting(String, Value),
    SetOptions(crate::preferences::Changes),
    EditNumber(&'static str, i64, i64, i64, bool),
    SaveNumber,
    ChooseOption,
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
    QueueAction(String, console_host::transfer::Action),
    CatalogFetch,
    CatalogDetail(String),
    CatalogInstall,
    Save(crate::saves::Action),
    LogsClear,
    ConsoleExec(String),
    RunCommand,
    SaveEditorText,
    EndEditing,
    WarpGo,
    BindClearPort(usize),
    ControllerAssign(usize, i64),
    ControllerPage(usize),
    ControllerCapture(CaptureTarget),
    ControllerAdjust(usize, ControllerNumber, i32),
    ControllerReset(usize),
    ControllerRumble(usize, bool),
    ControllerDeadzoneToggle(usize, bool),
    ControllerForceRumble(usize, bool),
    ControllerCancelCapture,
    AchievementClear(String),
    AchievementsClearAll,
    EditorSetNumber(String, i64),
    EditorSetString(String, String),
    EditorSetBool(String, bool),
    EditorToggleGroup(String, i32, bool),
    EditorItemBit(i32, bool),
    EditorItemsAll(bool),
    EditorBugToggle(i32, i32, bool),
    EditorPicker(String),
    EditorGroup(String, bool),
    CatalogSort(i32),
    CatalogCategory(String),
    CatalogPage(i32),
    OpenDataFolder,
    PickDataFolder,
    ResetDataFolder,
    ToggleSentry,
    MenuBarToggle,
    Preset(bool),
    ConfirmMismatch,
    ModalClose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    KeyButton(usize, u16),
    KeyAxis(usize, u16),
    PadButton(usize, u16),
    PadAxis(usize, u16),
    Action(usize, usize),
}

impl CaptureTarget {
    pub fn port(self) -> usize {
        match self {
            CaptureTarget::KeyButton(port, _)
            | CaptureTarget::KeyAxis(port, _)
            | CaptureTarget::PadButton(port, _)
            | CaptureTarget::PadAxis(port, _)
            | CaptureTarget::Action(port, _) => port,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControllerNumber {
    StickDeadzone,
    SubstickDeadzone,
    LeftTrigger,
    RightTrigger,
    RumbleLow,
    RumbleHigh,
}

#[derive(Clone)]
pub struct Modal {
    pub title: String,
    pub body: String,
    pub actions: Vec<(String, PanelAction)>,
}

impl Modal {
    fn vertical(&self, size: (f32, f32)) -> bool {
        self.actions.len() > 2 || (size.0 <= 520. && size.1 > 400.)
    }

    pub fn is_preset(&self) -> bool {
        matches!(self.actions.first(), Some((_, PanelAction::Preset(_))))
    }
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
    pub modal_epoch: u64,
    pub menu_open: bool,
    pub settings: Option<Value>,
    pub initial: crate::preferences::Changes,
    pub folder_path: String,
    pub folder_name: String,
    pub folder_pending: bool,
    pub folder_default: bool,
    pub render_size: (u32, u32),
    pub mods: Option<Value>,
    pub mod_queue: console_host::transfer::Queue,
    pub saves: Option<crate::saves::Library>,
    pub logs: Vec<Value>,
    pub console_lines: Vec<String>,
    pub console_input: Rc<RefCell<TextFieldState>>,
    pub warp: Option<Value>,
    pub binds: Option<Value>,
    pub controllers: crate::input_map::ControllerSnapshot,
    pub controller_page: usize,
    pub controller_capture: Option<CaptureTarget>,
    pub controller_capture_armed: bool,
    pub achievements: Option<Value>,
    pub editor: Option<Value>,
    pub catalog: CatalogState,
    pub speedrun: bool,
    pub prelaunch: bool,
    pub languages: &'static [usize],
    pub number: Option<(&'static str, i64, i64, bool)>,
    pub number_text: Rc<RefCell<TextFieldState>>,
    pub text_focused: Rc<Cell<bool>>,
    pub sentry_available: bool,
    pub sentry_ok: bool,
    pub saves_error: Option<String>,
    pub save_import: Option<crate::saves::Import>,
    pub dp_size: (f32, f32),
    pub search_input: Rc<RefCell<TextFieldState>>,
    pub log_filter: Rc<RefCell<TextFieldState>>,
    pub editor_text: Rc<RefCell<TextFieldState>>,
    pub editor_text_key: String,
    navigation: Navigation,
}

impl PanelData {
    pub fn act(&self, action: PanelAction) {
        *self.pending.borrow_mut() = Some(action);
    }

    pub fn show_modal(&mut self, modal: Modal) {
        self.number = None;
        self.save_import = None;
        self.modal_epoch = self.modal_epoch.wrapping_add(1);
        self.modal = Some(modal);
    }

    pub fn hide_modal(&mut self) {
        self.number = None;
        self.save_import = None;
        self.modal_epoch = self.modal_epoch.wrapping_add(1);
        self.modal = None;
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
const LANG_LABELS: &[&str] = &["English", "German", "French", "Spanish", "Italian", "", "Japanese"];
const TARGET_LABELS: &[&str] = &["Hybrid", "Hold", "Switch"];
const MENU_SCALING_LABELS: &[&str] = &["GameCube", "Wii", "Dusklight"];
const GREATSPIN_LABELS: &[&str] = &["Off", "After Learning Skill", "Always"];
const ARMOR_LABELS: &[&str] = &["Normal", "On Damage", "Double Defense", "Invincible", "Cosmetic"];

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
        Section { title: "", rows: &[
            sp("backend.isoPath", "Disc Image", "disc"),
            sp("dataFolder", "Data Folder", "datafolder"),
            en("game.language", "Language", LANG_LABELS),
            en("backend.graphicsBackend", "Graphics Backend", &[]),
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
            Row { key: "touchLayout", label: "Customize Layout", kind: Kind::Special("touchlayout"), disabled: Disabled::TouchOff },
            Row { key: "game.touchTargeting", label: "Touch Targeting", kind: Kind::Enum(TARGET_LABELS), disabled: Disabled::TouchOff },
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
            bs("game.noHitStun", "No Hit Stun", Disabled::Speedrun),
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
    }
}

fn mods_view(data: &PanelData, online: bool, selected: &Option<String>) -> View {
    let tab_row = tab_strip(data, usize::from(online), vec![
        ("Installed", Panel::Mods { online: false, selected: None }.into()),
        ("Online", Panel::Mods { online: true, selected: None }.into()),
    ]);
    let mut rows = vec![];
    if !online {
        rows.push(row_button("Install from file".into(), "".into(), false, data, PanelAction::ModInstallFile));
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
                    data,
                    PanelAction::ModToggle(id.clone(), !enabled),
                ));
                if selected.as_deref() == Some(id.as_str()) {
                    if let Some(reason) = entry["failureReason"].as_str().filter(|text| !text.is_empty()) {
                        rows.push(section_title(reason));
                    }
                    if failed || suspended {
                        rows.push(row_button("Reactivate".into(), String::new(), false, data, PanelAction::ModToggle(id.clone(), true)));
                    }
                    let desc = entry.get("description").and_then(|v| v.as_str()).unwrap_or("");
                    if !desc.is_empty() {
                        rows.push(Text(desc.to_string()).font_family("Fira Sans").size(15.sp()).color(MUTED).modifier(Modifier::new().padding_values(repose_core::PaddingValues { left: 14.dp(), right: 14.dp(), top: 0.dp(), bottom: 4.dp() })));
                    }
                    rows.push(row_button("Reload".into(), "".into(), false, data, PanelAction::ModReload(id.clone())));
                    rows.push(row_button("Logs".into(), "".into(), false, data, PanelAction::OpenPanel(Panel::Logs { filter: id.clone() })));
                    let can_uninstall = entry.get("canUninstall").and_then(|v| v.as_bool()).unwrap_or(false);
                    rows.push(row_button("Uninstall".into(), "".into(), !can_uninstall, data, PanelAction::ModUninstall(id.clone())));
                } else {
                    rows.push(row_button("Details".into(), "›".into(), false, data,
                        Panel::Mods { online: false, selected: Some(id) }.into()));
                }
            }
        }
        queue_rows(data, &mut rows);
    } else if data.catalog.detail_loading {
        rows.push(section_title("Loading mod details…"));
    } else if let Some(detail) = &data.catalog.detail {
        rows.push(section_title(detail["name"].as_str().unwrap_or_default()));
        let reason = crate::mods::incompatible(detail);
        rows.push(row_button("Install".into(), detail["version"].as_str().unwrap_or_default().into(), reason.is_some(), data, PanelAction::CatalogInstall));
        if let Some(reason) = reason { rows.push(section_title(reason)); }
        if let Some(desc) = detail["description"].as_str().filter(|text| !text.is_empty()) {
            rows.push(Text(desc.to_string()).font_family("Fira Sans").size(15.sp()).color(TEXT).modifier(Modifier::new().padding(14.dp())));
        }
    } else {
        rows.push(field(data, data.search_input.clone(), "Search mods", |_| PanelAction::CatalogFetch));
        rows.push(row_button("Refresh catalog".into(), "".into(), false, data, PanelAction::CatalogFetch));
        let sort_names = ["Featured", "Downloads", "Endorsements", "Updated", "Newest", "Name"];
        let sort_label = sort_names.get(data.catalog.sort.max(0) as usize).copied().unwrap_or("Featured");
        let sort = |delta: i32| PanelAction::CatalogSort((data.catalog.sort + delta).rem_euclid(sort_names.len() as i32));
        rows.push(stepper(data, "Sort by", sort_label.into(), sort(-1), sort(1)));
        let mut categories = vec![("", "All")];
        if let Some(page) = data.catalog.page.as_ref()
            && let Some(items) = page["categories"].as_array() {
            categories.extend(items.iter().filter_map(|entry| Some((entry["slug"].as_str()?, entry["name"].as_str()?))));
        }
        let current = categories.iter().position(|(slug, _)| *slug == data.catalog.category).unwrap_or(0);
        let category = |delta: isize| {
            let index = (current as isize + delta).rem_euclid(categories.len() as isize) as usize;
            PanelAction::CatalogCategory(categories[index].0.into())
        };
        rows.push(stepper(data, "Category", categories[current].1.into(), category(-1), category(1)));
        let count = data.catalog.page.as_ref().and_then(|page| page["pageCount"].as_i64())
            .unwrap_or(1).clamp(1, i32::MAX as i64) as i32;
        let page = data.catalog.page_num.clamp(1, count);
        rows.push(stepper(data, "Page", format!("{page} / {count}"),
            PanelAction::CatalogPage(if page == 1 { count } else { page - 1 }),
            PanelAction::CatalogPage(if page == count { 1 } else { page + 1 })));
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
                                data,
                                PanelAction::CatalogDetail(id),
                            ));
                        }
                    }
                }
            }
            _ => rows.push(section_title("Catalog not loaded yet.")),
        }
    }
    tabbed_box(data, tab_row, rows)
}

fn queue_rows(data: &PanelData, rows: &mut Vec<View>) {
    use console_host::transfer::{Action, Status::*};
    if data.mod_queue.jobs().is_empty() { return; }
    rows.push(section_title("Downloads"));
    for job in data.mod_queue.jobs() {
        let (status, actions): (String, &[_]) = match &job.status {
            Queued => ("Queued".into(), &[Action::Pause, Action::Cancel]),
            Running => (format!("{} / {} KiB", job.completed().div_ceil(1024), job.total.div_ceil(1024)), &[Action::Pause, Action::Cancel]),
            Paused => ("Paused".into(), &[Action::Resume, Action::Cancel]),
            Installing => ("Installing…".into(), &[]),
            Installed => ("Installed".into(), &[Action::Clear]),
            Failed(message) => (message.clone(), &[Action::Retry, Action::Clear]),
            Canceled => ("Canceled".into(), &[Action::Retry, Action::Clear]),
        };
        rows.push(Text(format!("{} · {status}", job.name)).font_family("Fira Sans").size(16.sp()).color(TEXT));
        for &action in actions {
            rows.push(row_button(format!("{action:?}"), String::new(), false, data, PanelAction::QueueAction(job.id.clone(), action)));
        }
    }
}

fn saves_view(data: &PanelData, save_name: &str, backups_open: bool) -> View {
    use crate::saves::{Action as A, Mutation as M, BACKUP_RETENTION};
    let info = |s: &str| Text(s.to_owned()).font_family("Fira Sans").size(16.sp()).color(TEXT);
    let button = |label: &str, action| option_button(data, label, false, PanelAction::Save(action));
    let mut rows = Vec::new();
    let mut details = Vec::new();
    let Some(library) = &data.saves else {
        if let Some(error) = &data.saves_error {
            rows.push(info(error));
            rows.push(row_button("Retry".into(), String::new(), false, data, PanelAction::Save(A::Refresh)));
        } else {
            rows.push(info("Reading memory card…"));
        }
        return window_box("Saves", data, scroll_column(data, rows));
    };
    if backups_open && let Some(entry) = library.entries.iter().find(|e| e.name == save_name) {
        rows.push(section_title(&entry.label));
        for backup in &entry.backups {
            rows.push(row_button(backup.modified.format("%Y-%m-%d %H:%M:%S").to_string(), "›".into(), false,
                data, PanelAction::ChooseOption));
        }
        if let Some(backup) = entry.backups.get(data.selection().min(entry.backups.len().saturating_sub(1))) {
            details.push(info(&backup.path.file_name().unwrap_or_default().to_string_lossy()));
            details.push(button("Restore This Backup…", A::Ask(M::Restore(entry.name.clone(), backup.path.clone()))));
            details.push(button("Delete This Backup…", A::Ask(M::RemoveBackup(entry.name.clone(), backup.path.clone()))));
        } else {
            details.push(section_title("No backups yet"));
        }
        details.push(info(&format!("The {BACKUP_RETENTION} most recent backups are preserved.")));
        return window_box("Backups", data, panes(data, rows, details));
    }
    for entry in &library.entries {
        rows.push(row_button(entry.label.clone(), "›".into(), false, data, PanelAction::ChooseOption));
    }
    if let Some(entry) = library.entries.get(data.selection().min(library.entries.len().saturating_sub(1))) {
        details.push(section_title(&entry.label));
        details.push(info(entry.summary.as_deref().unwrap_or("No save file.")));
        if !entry.registered {
            details.push(info("No registered game mode uses this save."));
        }
        details.push(button("Import Save…", A::Pick));
        if entry.summary.is_some() {
            details.push(button("Export Save…", A::Export(entry.name.clone())));
            details.push(button("Create Backup", A::Backup(entry.name.clone())));
        }
        details.push(option_button(data, &format!("Backups ({})", entry.backups.len()), false,
            PanelAction::OpenPanel(Panel::Saves { save_name: entry.name.clone(), backups_open: true })));
        if entry.summary.is_some() {
            details.push(button("Delete Save…", A::Ask(M::Delete(entry.name.clone()))));
        }
        if !entry.mods.is_empty() {
            details.push(section_title("Mod Data"));
            for (id, version, size) in &entry.mods {
                details.push(info(&format!("{id} {version} · {} KiB", size.div_ceil(1024))));
                details.push(button("Delete Mod Data…", A::Ask(M::DeleteMod(entry.name.clone(), id.clone()))));
            }
        }
    }
    if library.has_image {
        details.push(section_title("Memory Card"));
        details.push(button("Export Full Card Image…", A::ExportCard));
    }
    window_box("Saves", data, panes(data, rows, details))
}

fn logs_view(data: &PanelData) -> View {
    let filter = data.log_filter.borrow().text.clone();
    let mut rows = vec![
        row_button("Clear Log".into(), "".into(), false, data, PanelAction::LogsClear),
        field(data, data.log_filter.clone(), "Filter by mod or text", |_| PanelAction::EndEditing),
    ];
    let level_names = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"];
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
    let lines = data.console_lines.iter().map(|line| {
        Text(line.clone()).font_family("Noto Mono").size(15.sp()).color(TEXT)
    }).collect();
    let command = field(data, data.console_input.clone(), "Command", PanelAction::ConsoleExec);
    let run = row_button("Run".into(), String::new(), false, data, PanelAction::RunCommand);
    let input = Row(Modifier::new().fill_max_width().gap(8.dp()).padding(16.dp())).child(vec![
        Box(Modifier::new().weight(1.)).child(command),
        Box(Modifier::new().width(92.dp())).child(run),
    ]);
    window_box("Command Console", data, Column(Modifier::new().fill_max_size()).child(vec![
        Box(Modifier::new().fill_max_width().weight(1.)).child(scroll_column(data, lines)), input,
    ]))
}

fn warp_view(data: &PanelData, region_idx: usize, map_idx: usize, room_idx: usize, point_idx: usize, layer: i32, internal: bool) -> View {
    let regions = data.warp.as_ref().and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
        value[key].as_array().map(Vec::as_slice).unwrap_or_default()
    }
    let maps = regions.get(region_idx).map(|region| list(region, "maps")).unwrap_or_default();
    let rooms = maps.get(map_idx).map(|map| list(map, "rooms")).unwrap_or_default();
    let points = rooms.get(room_idx).map(|room| list(room, "points")).unwrap_or_default();
    let open = |region, map, room, point, layer, internal| PanelAction::OpenPanel(Panel::Warp { region, map, room, point, layer, internal });
    let toggle = open(region_idx, map_idx, room_idx, point_idx, layer, !internal);
    let mut rows = vec![control(data, "Show internal names".into(), if internal { "On" } else { "Off" }.into(),
        false, false, toggle.clone(), Some([toggle.clone(), toggle]))];
    let label = |value: &Value, key: &str| value[key].as_str().unwrap_or("–").to_owned();
    let region = |index| open(index, 0, 0, 0, layer, internal);
    let map = |index| open(region_idx, index, 0, 0, layer, internal);
    let room = |index| open(region_idx, map_idx, index, 0, layer, internal);
    let point = |index| open(region_idx, map_idx, room_idx, index, layer, internal);
    let layer_at = |value| open(region_idx, map_idx, room_idx, point_idx, value, internal);
    for (title, index, values, select) in [
        ("Region", region_idx, regions.iter().map(|v| label(v, "name")).collect::<Vec<_>>(), &region as &dyn Fn(usize) -> PanelAction),
        ("Map", map_idx, maps.iter().map(|v| label(v, if internal { "labelInternal" } else { "label" })).collect(), &map),
        ("Room", room_idx, rooms.iter().map(|v| v["roomNo"].to_string()).collect(), &room),
        ("Point", point_idx, points.iter().map(Value::to_string).collect(), &point),
    ] {
        let count = values.len();
        if count == 0 { continue; }
        let index = index.min(count - 1);
        rows.push(stepper(data, title, values[index].clone(), select((index + count - 1) % count), select((index + 1) % count)));
    }
    rows.push(stepper(data, "Layer", layer.to_string(), layer_at((layer - 1).max(-1)), layer_at((layer + 1).min(15))));
    rows.push(row_button("Warp".into(), String::new(), maps.is_empty(), data, PanelAction::WarpGo));
    window_box("Warp", data, scroll_column(data, rows))
}

fn controller_view(data: &PanelData, port: usize) -> View {
    use crate::input_map::{AxisSnapshot, DeviceInfo};
    let port = port.min(3);
    let tabs = ["Port 1", "Port 2", "Port 3", "Port 4"].into_iter().enumerate()
        .map(|(port, title)| (title, Panel::Controller { port }.into())).collect();
    let strip = tab_strip(data, port, tabs);
    let snapshot = &data.controllers.ports[port];
    let device: Option<DeviceInfo> = snapshot.device.clone();
    let keyboard = snapshot.keyboard_active;
    let mut rows = vec![];
    rows.push(row_button("Cancel Binding".into(), "".into(), false, data, PanelAction::ControllerCancelCapture));
    rows.push(section_title("Device"));
    let selected_device = device.as_ref().map(|device| device.id as i64);
    rows.push(row_button(
        "None".into(),
        if selected_device.is_none() && !keyboard { "Selected" } else { "" }.into(),
        false,
        data,
        PanelAction::ControllerAssign(port, -2),
    ));
    rows.push(row_button(
        "Keyboard".into(),
        if keyboard { "Selected" } else { "" }.into(),
        false,
        data,
        PanelAction::ControllerAssign(port, -1),
    ));
    for entry in &data.controllers.devices {
        rows.push(row_button(
            entry.name.clone(),
            if selected_device == Some(entry.id as i64) { "Selected" } else { "" }.into(),
            false,
            data,
            PanelAction::ControllerAssign(port, entry.id as i64),
        ));
    }
    rows.push(section_title("Options"));
    let led_key = format!("game.enableLED_port{port}");
    let led = setting_get(data, &led_key).and_then(Value::as_bool).unwrap_or(true);
    rows.push(row_button(
        "Enable LED Status".into(),
        if led { "On" } else { "Off" }.into(),
        false,
        data,
        PanelAction::SetSetting(led_key, json!(!led)),
    ));
    let deadzones = snapshot.mapping.dead_zones.use_deadzones;
    rows.push(row_button(
        "Enable Dead Zones".into(),
        if deadzones { "On" } else { "Off" }.into(),
        device.is_none(),
        data,
        PanelAction::ControllerDeadzoneToggle(port, !deadzones),
    ));
    rows.push(row_button(
        "Restore Controller Defaults".into(),
        "".into(),
        device.is_none(),
        data,
        PanelAction::ControllerReset(port),
    ));

    let page = data.controller_page.min(4);
    rows.push(section_title("Pages"));
    for (index, label) in ["Buttons", "Triggers", "Sticks", "Rumble", "Custom Action Bindings"].into_iter().enumerate() {
        rows.push(row_button(
            label.into(),
            if page == index { "Selected" } else { "" }.into(),
            false,
            data,
            PanelAction::ControllerPage(index),
        ));
    }

    let capturing_target = data.controller_capture;
    let axis_label = |axis: &AxisSnapshot| -> String {
        if axis.native_axis >= 0 {
            let base = console_input::bindings::SDL_AXIS_NAMES
                .get(axis.native_axis as usize)
                .copied()
                .unwrap_or("Unknown");
            format!("{base}{}", if axis.sign < 0 { "-" } else { "+" })
        } else if axis.native_button >= 0 {
            console_input::bindings::sdl_button_name(axis.native_button as u32).to_string()
        } else {
            "Not Bound".to_string()
        }
    };
    let keyboard_or_pad_rows = |rows: &mut Vec<View>,
                                buttons: &[usize],
                                axes: &[usize]| {
        if keyboard {
            for &index in buttons {
                let pad_button = console_input::bindings::BUTTON_ORDER[index];
                let name = console_input::bindings::button_name(pad_button);
                let capture = CaptureTarget::KeyButton(port, pad_button);
                let value = if capturing_target == Some(capture) {
                    "Press a key…".to_string()
                } else {
                    console_input::bindings::key_name(snapshot.keyboard_buttons[index]).to_string()
                };
                rows.push(row_button(name.into(), value, false, data, PanelAction::ControllerCapture(capture)));
            }
            for &index in axes {
                let pad_axis = console_input::bindings::AXIS_ORDER[index];
                let name = console_input::bindings::axis_name(pad_axis);
                let capture = CaptureTarget::KeyAxis(port, pad_axis);
                let value = if capturing_target == Some(capture) {
                    "Press a key…".to_string()
                } else {
                    console_input::bindings::key_name(snapshot.keyboard_axes[index]).to_string()
                };
                rows.push(row_button(name.into(), value, false, data, PanelAction::ControllerCapture(capture)));
            }
        } else if device.is_some() {
            for &index in buttons {
                let pad_button = console_input::bindings::BUTTON_ORDER[index];
                let name = console_input::bindings::button_name(pad_button);
                let capture = CaptureTarget::PadButton(port, pad_button);
                let value = if capturing_target == Some(capture) {
                    "Press a button…".to_string()
                } else {
                    console_input::bindings::sdl_button_name(snapshot.pad_buttons[index]).to_string()
                };
                rows.push(row_button(name.into(), value, false, data, PanelAction::ControllerCapture(capture)));
            }
            for &index in axes {
                let pad_axis = console_input::bindings::AXIS_ORDER[index];
                let name = console_input::bindings::axis_name(pad_axis);
                let capture = CaptureTarget::PadAxis(port, pad_axis);
                let value = if capturing_target == Some(capture) {
                    "Move an axis…".to_string()
                } else {
                    axis_label(&snapshot.pad_axes[index])
                };
                rows.push(row_button(name.into(), value, false, data, PanelAction::ControllerCapture(capture)));
            }
        }
    };

    match page {
        0 => {
            rows.push(section_title("Buttons"));
            if keyboard || device.is_some() {
                keyboard_or_pad_rows(&mut rows, &[0, 1, 2, 3, 4, 5], &[]);
                rows.push(section_title("D-Pad"));
                keyboard_or_pad_rows(&mut rows, &[8, 9, 10, 11], &[]);
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        1 => {
            rows.push(section_title("Triggers"));
            if keyboard || device.is_some() {
                keyboard_or_pad_rows(&mut rows, &[6, 7], &[8, 9]);
                if device.is_some() {
                    rows.push(section_title("Emulated Trigger Thresholds"));
                    for (value, label, key) in [
                        (
                            snapshot.mapping.dead_zones.left_trigger_activation_zone,
                            "L Threshold",
                            ControllerNumber::LeftTrigger,
                        ),
                        (
                            snapshot.mapping.dead_zones.right_trigger_activation_zone,
                            "R Threshold",
                            ControllerNumber::RightTrigger,
                        ),
                    ] {
                        let percent = ((value as f32 * 100.0 / 32767.0) + 0.5) as i32;
                        rows.push(stepper(
                            data,
                            label,
                            format!("{percent}%"),
                            PanelAction::ControllerAdjust(port, key, -5),
                            PanelAction::ControllerAdjust(port, key, 5),
                        ));
                    }
                }
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        2 => {
            rows.push(section_title("Control Stick"));
            if keyboard || device.is_some() {
                keyboard_or_pad_rows(&mut rows, &[], &[2, 3, 1, 0]);
                if device.is_some() {
                    let percent = ((snapshot.mapping.dead_zones.stick_dead_zone as f32 * 100.0 / 32767.0) + 0.5) as i32;
                    rows.push(stepper(
                        data,
                        "Deadzone",
                        format!("{percent}%"),
                        PanelAction::ControllerAdjust(port, ControllerNumber::StickDeadzone, -5),
                        PanelAction::ControllerAdjust(port, ControllerNumber::StickDeadzone, 5),
                    ));
                }
                rows.push(section_title("C Stick"));
                keyboard_or_pad_rows(&mut rows, &[], &[6, 7, 5, 4]);
                if device.is_some() {
                    let percent = ((snapshot.mapping.dead_zones.substick_dead_zone as f32 * 100.0 / 32767.0) + 0.5) as i32;
                    rows.push(stepper(
                        data,
                        "Deadzone",
                        format!("{percent}%"),
                        PanelAction::ControllerAdjust(port, ControllerNumber::SubstickDeadzone, -5),
                        PanelAction::ControllerAdjust(port, ControllerNumber::SubstickDeadzone, 5),
                    ));
                }
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        3 => {
            if device.is_some() {
                rows.push(section_title("Rumble"));
                let testing = crate::input_map::Mapper::rumble_testing() == Some(port);
                rows.push(row_button(
                    "Test Rumble".into(),
                    if testing { "Stop" } else { "Start" }.into(),
                    false,
                    data,
                    PanelAction::ControllerRumble(port, !testing),
                ));
                rows.push(row_button(
                    "Use Device Haptics".into(),
                    if snapshot.force_device_rumble { "On" } else { "Off" }.into(),
                    false,
                    data,
                    PanelAction::ControllerForceRumble(port, !snapshot.force_device_rumble),
                ));
                for (value, label, key) in [
                    (snapshot.rumble_low, "Low Rumble Frequency", ControllerNumber::RumbleLow),
                    (snapshot.rumble_high, "High Rumble Frequency", ControllerNumber::RumbleHigh),
                ] {
                    let percent = ((value as f32 / 32767.0 * 100.0) + 0.5) as i32;
                    rows.push(stepper(
                        data,
                        label,
                        format!("{percent}%"),
                        PanelAction::ControllerAdjust(port, key, -5),
                        PanelAction::ControllerAdjust(port, key, 5),
                    ));
                }
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        _ => {
            rows.push(section_title("Custom Action Bindings"));
            if let Some(binds) = data.binds.as_ref().and_then(|b| b.as_array()) {
                for (action_idx, action) in binds.iter().enumerate() {
                    let name = action.get("name").and_then(Value::as_str).unwrap_or("");
                    let value = action
                        .get("ports")
                        .and_then(|p| p.as_array())
                        .and_then(|ports| ports.get(port))
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    let is_capturing = data.controller_capture == Some(CaptureTarget::Action(port, action_idx));
                    let label = if is_capturing {
                        if keyboard { "Press a key…".to_string() } else { "Press a button…".to_string() }
                    } else if value == -1 {
                        "Unbound".to_string()
                    } else if keyboard {
                        console_input::bindings::key_name(value as i32).to_string()
                    } else {
                        console_input::bindings::sdl_button_name(value as u32).to_string()
                    };
                    rows.push(row_button(
                        name.to_string(),
                        label,
                        false,
                        data,
                        PanelAction::ControllerCapture(CaptureTarget::Action(port, action_idx)),
                    ));
                }
            }
            rows.push(row_button("Clear Port".into(), "".into(), false, data, PanelAction::BindClearPort(port)));
        }
    }
    tabbed_box(data, strip, rows)
}
fn achievements_view(data: &PanelData) -> View {
    let mut rows = vec![row_button("Clear All".into(), "".into(), false, data, PanelAction::AchievementsClearAll)];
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
                data,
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
    let tab_row_view = tab_strip(data, tab, tabs.into_iter().enumerate()
        .map(|(tab, name)| (name, Panel::EditorDev { tab, picking: None }.into())).collect());
    let mut rows = vec![];
    if snap.is_none() || snap.and_then(|s| s.get("available")).and_then(|v| v.as_bool()) != Some(true) {
        rows.push(section_title("No save data loaded."));
        return tabbed_box(data, tab_row_view, rows);
    }
    let snap = snap.unwrap();
    if let Some(pick_key) = picking {
        rows.push(row_button("‹ Back".into(), "".into(), false, data, PanelAction::ClosePanel));
        if pick_key == "obtained" {
            rows.push(row_button("Select All".into(), "".into(), false, data, PanelAction::EditorItemsAll(true)));
            rows.push(row_button("Select None".into(), "".into(), false, data, PanelAction::EditorItemsAll(false)));
            if let Some(items) = snap.get("allItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let owned = item.get("owned").and_then(|v| v.as_bool()).unwrap_or(false);
                    rows.push(row_button(name, if owned { "Owned" } else { "" }.into(), false, data, PanelAction::EditorItemBit(id as i32, !owned)));
                }
            }
        } else if ["equipX", "equipY", "comboX", "comboY", "clothes", "sword", "shield", "scent"].contains(&pick_key.as_str()) {
            if let Some(items) = snap.get("equipItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, "".into(), false, data, PanelAction::EditorSetNumber(pick_key.clone(), id)));
                }
            }
        } else if pick_key.starts_with("slot") {
            let slot: usize = pick_key[4..].parse().unwrap_or(0);
            rows.push(row_button("Default".into(), "".into(), false, data, PanelAction::EditorSetNumber(format!("slotDefault{slot}"), 0)));
            if let Some(items) = snap.get("equipItems").and_then(|v| v.as_array()) {
                for item in items {
                    let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, "".into(), false, data, PanelAction::EditorSetNumber(pick_key.clone(), id)));
                }
            }
        } else if pick_key.starts_with("text:") {
            let key = pick_key[5..].to_string();
            rows.push(field(data, data.editor_text.clone(), "Text",
                move |text| PanelAction::EditorSetString(key.clone(), text)));
            rows.push(row_button("Set".into(), String::new(), false, data, PanelAction::SaveEditorText));
        } else if pick_key == "group:poe" {
            rows.push(row_button("All 60".into(), "".into(), false, data, PanelAction::EditorSetNumber("poeSouls".into(), 60)));
            rows.push(row_button("Clear".into(), "".into(), false, data, PanelAction::EditorSetNumber("poeSouls".into(), 0)));
            let current = snap.get("poeSouls").and_then(|v| v.as_i64()).unwrap_or(0);
            rows.push(row_button("Collected".into(), format!("{current}"), false, data, PanelAction::EditorSetNumber("poeSouls".into(), (current + 1).min(60))));
        } else if pick_key == "group:maxlife" {
            rows.push(row_button("3 Hearts".into(), "".into(), false, data, PanelAction::EditorSetNumber("maxLifePreset3".into(), 0)));
            rows.push(row_button("20 Hearts".into(), "".into(), false, data, PanelAction::EditorSetNumber("maxLifePreset20".into(), 0)));
            let current = snap.get("maxLife").and_then(|v| v.as_i64()).unwrap_or(15);
            for delta in [-5i64, -1, 1, 5] {
                let label = format!("Max Life {current} ({:+})", delta);
                rows.push(row_button(label, "".into(), false, data, PanelAction::EditorSetNumber("maxLifeHearts".into(), (current + delta).clamp(15, 100))));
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
                rows.push(row_button(format!("Male {name}"), if male_owned { "Owned" } else { "" }.into(), false, data, PanelAction::EditorBugToggle(species, 0, !male_owned)));
                rows.push(row_button(format!("Female {name}"), if female_owned { "Owned" } else { "" }.into(), false, data, PanelAction::EditorBugToggle(species, 1, !female_owned)));
                rows.push(section_title("Given to Agitha"));
                rows.push(row_button(format!("Male {name}"), if male_given { "Given" } else { "" }.into(), false, data, PanelAction::EditorBugToggle(species, 2, !male_given)));
                rows.push(row_button(format!("Female {name}"), if female_given { "Given" } else { "" }.into(), false, data, PanelAction::EditorBugToggle(species, 3, !female_given)));
            }
        } else if pick_key.starts_with("fish") {
            let species: usize = pick_key[4..].parse().unwrap_or(0);
            if let Some(fish) = snap.get("fish").and_then(|v| v.as_array()).and_then(|a| a.get(species)) {
                let name = fish.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                rows.push(section_title(&name));
                let caught = fish.get("caught").and_then(|v| v.as_i64()).unwrap_or(0);
                let biggest = fish.get("biggest").and_then(|v| v.as_i64()).unwrap_or(0);
                rows.push(row_button("Caught".into(), format!("{caught}"), false, data, PanelAction::EditorSetNumber(format!("fishCaught{species}"), (caught + 1).min(999))));
                rows.push(row_button("Biggest (cm)".into(), format!("{biggest}"), false, data, PanelAction::EditorSetNumber(format!("fishBiggest{species}"), (biggest + 1).min(255))));
            }
        } else if pick_key.starts_with("group:") {
            let group = &pick_key[6..];
            rows.push(row_button("Select All".into(), "".into(), false, data, PanelAction::EditorGroup(group.to_string(), true)));
            rows.push(row_button("Select None".into(), "".into(), false, data, PanelAction::EditorGroup(group.to_string(), false)));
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
                rows.push(row_button(name.clone(), if *owned { "Owned" } else { "" }.into(), false, data, PanelAction::EditorToggleGroup(group.to_string(), bridge_index, !owned)));
            }
        }
        return tabbed_box(data, tab_row_view, rows);
    }
    let num_row = |rows: &mut Vec<View>, data: &PanelData, label: &str, key: &str, value: i64, min: i64, max: i64| {
        rows.push(stepper(data, label, value.to_string(),
            PanelAction::EditorSetNumber(key.into(), value.saturating_sub(1).max(min)),
            PanelAction::EditorSetNumber(key.into(), value.saturating_add(1).min(max))));
    };
    let geti = |key: &str| snap.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
    match tab {
        0 => {
            rows.push(section_title("Player"));
            rows.push(row_button("Player Name".into(), snap.get("playerName").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, data, PanelAction::EditorPicker("text:playerName".into())));
            rows.push(row_button("Horse Name".into(), snap.get("horseName").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, data, PanelAction::EditorPicker("text:horseName".into())));
            num_row(&mut rows, data, "Max Health", "maxLife", geti("maxLife"), 0, 65535);
            num_row(&mut rows, data, "Health", "life", geti("life"), 0, 65535);
            num_row(&mut rows, data, "Rupees", "rupees", geti("rupees"), 0, geti("rupeeMax"));
            num_row(&mut rows, data, "Max Oil", "maxOil", geti("maxOil"), 0, 65535);
            num_row(&mut rows, data, "Oil", "oil", geti("oil"), 0, 65535);
            rows.push(section_title("Equipment"));
            for (key, label) in [("equipX", "Equip X"), ("equipY", "Equip Y"), ("comboX", "Combo Equip X"), ("comboY", "Combo Equip Y")] {
                let id = geti(key);
                let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                rows.push(row_button(label.into(), name, false, data, PanelAction::EditorPicker(format!("{key}"))));
            }
            for (key, label) in [("clothes", "Clothes"), ("sword", "Sword"), ("shield", "Shield"), ("scent", "Scent")] {
                let id = geti(key);
                let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                rows.push(row_button(label.into(), name, false, data, PanelAction::EditorPicker(format!("{key}"))));
            }
            let wallet_names = ["Normal", "Big", "Giant"];
            rows.push(row_button("Wallet Size".into(), wallet_names.get(geti("wallet") as usize).copied().unwrap_or("?").into(), false, data, PanelAction::EditorSetNumber("wallet".into(), (geti("wallet") + 1) % 3)));
            let form_names = ["Human", "Wolf"];
            rows.push(row_button("Form".into(), form_names.get(geti("form") as usize).copied().unwrap_or("?").into(), false, data, PanelAction::EditorSetNumber("form".into(), 1 - geti("form"))));
            rows.push(section_title("World"));
            num_row(&mut rows, data, "Day", "day", geti("day"), 0, 65535);
            num_row(&mut rows, data, "Hour", "hour", geti("hour"), 0, 23);
            num_row(&mut rows, data, "Minute", "minute", geti("minute"), 0, 59);
            num_row(&mut rows, data, "Transform Level", "transformLevel", geti("transformLevel"), 0, 4);
            num_row(&mut rows, data, "Twilight Clear Level", "twilightClear", geti("twilightClear"), 0, 3);
        }
        1 => {
            rows.push(section_title("Save Location"));
            rows.push(row_button("Stage".into(), snap.get("stageLabel").and_then(|v| v.as_str()).unwrap_or("").to_string(), true, data, PanelAction::ClosePanel));
            num_row(&mut rows, data, "Room", "roomNo", geti("roomNo"), -128, 127);
            num_row(&mut rows, data, "Spawn ID", "spawnId", geti("spawnId"), 0, 255);
            rows.push(section_title("Horse Location"));
            rows.push(row_button("Horse Position".into(), snap.get("horsePos").and_then(|v| v.as_str()).unwrap_or("").to_string(), false, data, PanelAction::EditorPicker("text:horsePos".into())));
            num_row(&mut rows, data, "Horse Angle", "horseAngle", geti("horseAngle"), -32768, 32767);
            rows.push(row_button("Horse Stage".into(), snap.get("horseStageLabel").and_then(|v| v.as_str()).unwrap_or("").to_string(), true, data, PanelAction::ClosePanel));
            num_row(&mut rows, data, "Horse Room", "horseRoom", geti("horseRoom"), -128, 127);
            num_row(&mut rows, data, "Horse Spawn ID", "horseSpawn", geti("horseSpawn"), 0, 255);
        }
        2 => {
            rows.push(section_title("Item Wheel"));
            rows.push(row_button("Default All".into(), "".into(), false, data, PanelAction::EditorSetNumber("__slotDefaults".into(), 0)));
            rows.push(row_button("Clear All".into(), "".into(), false, data, PanelAction::EditorSetNumber("__slotClear".into(), 0)));
            if let Some(slots) = snap.get("slots").and_then(|v| v.as_array()) {
                for (slot, id) in slots.iter().enumerate() {
                    let item_id = id.as_i64().unwrap_or(0);
                    let name = snap.get("equipItems").and_then(|v| v.as_array()).and_then(|items| items.iter().find(|i| i.get("id").and_then(|x| x.as_i64()) == Some(item_id))).and_then(|i| i.get("name")).and_then(|v| v.as_str()).unwrap_or("None").to_string();
                    rows.push(row_button(format!("Slot {slot:02}"), name, false, data, PanelAction::EditorPicker(format!("slot{slot}"))));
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
            rows.push(row_button("Obtained Items".into(), "Edit".into(), false, data, PanelAction::EditorPicker("obtained".into())));
        }
        3 => {
            rows.push(section_title("Equipment"));
            for group in ["swords", "shields"] {
                let owned = snap.get(group).and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.get("owned").and_then(|x| x.as_bool()).unwrap_or(false)).count()).unwrap_or(0);
                let total = snap.get(group).and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                rows.push(row_button(group.to_string(), format!("{owned} / {total}"), false, data, PanelAction::EditorPicker(format!("group:{group}"))));
            }
            let clothing_owned = snap.get("clothingOwned").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Clothing".into(), format!("{clothing_owned} / 4"), false, data, PanelAction::EditorPicker("group:clothing".into())));
            rows.push(section_title("Key Items"));
            let fused_owned = snap.get("fusedShadows").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Fused Shadows".into(), format!("{fused_owned} / 3"), false, data, PanelAction::EditorPicker("group:fused".into())));
            let mirror_owned = snap.get("mirrorShards").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Mirror Shards".into(), format!("{mirror_owned} / 3"), false, data, PanelAction::EditorPicker("group:mirrors".into())));
            rows.push(section_title("Health & Souls"));
            rows.push(row_button("Poe Souls".into(), format!("{} / 60", geti("poeSouls")), false, data, PanelAction::EditorPicker("group:poe".into())));
            rows.push(row_button("Max Life".into(), format!("{} hearts + {} pieces", geti("maxLife") / 5, geti("maxLife") % 5), false, data, PanelAction::EditorPicker("group:maxlife".into())));
            rows.push(section_title("Golden Bugs"));
            if let Some(bugs) = snap.get("bugs").and_then(|v| v.as_array()) {
                for (i, bug) in bugs.iter().enumerate() {
                    let name = bug.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let label = bug.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, label, false, data, PanelAction::EditorPicker(format!("bug{i}"))));
                }
            }
            rows.push(section_title("Skills"));
            let skill_owned = snap.get("hiddenSkills").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Hidden Skills".into(), format!("{skill_owned} / 7"), false, data, PanelAction::EditorPicker("group:skills".into())));
            rows.push(section_title("Logs"));
            let letter_owned = snap.get("letters").and_then(|v| v.as_array()).map(|a| a.iter().filter(|e| e.as_bool().unwrap_or(false)).count()).unwrap_or(0);
            rows.push(row_button("Postman Letters".into(), format!("{letter_owned} / 16"), false, data, PanelAction::EditorPicker("group:letters".into())));
            rows.push(section_title("Fishing Log"));
            if let Some(fish) = snap.get("fish").and_then(|v| v.as_array()) {
                for (i, entry) in fish.iter().enumerate() {
                    let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    rows.push(row_button(name, label, false, data, PanelAction::EditorPicker(format!("fish{i}"))));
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
            rows.push(row_button("Enable Vibration".into(), if vib { "On" } else { "Off" }.into(), false, data, PanelAction::EditorSetBool("vibration".into(), !vib)));
            let targets = ["Hold", "Switch"];
            rows.push(row_button("Target Type".into(), targets.get(geti("targetType") as usize).copied().unwrap_or("?").into(), false, data, PanelAction::EditorSetNumber("targetType".into(), (geti("targetType") + 1) % 2)));
            let sounds = ["Mono", "Stereo", "Surround"];
            rows.push(row_button("Sound".into(), sounds.get(geti("soundMode") as usize).copied().unwrap_or("?").into(), false, data, PanelAction::EditorSetNumber("soundMode".into(), (geti("soundMode") + 1) % 3)));
        }
    }
    tabbed_box(data, tab_row_view, rows)
}

pub fn panel_view(data: &PanelData) -> View {
    let view = match &data.panel {
        Some(Panel::Settings { tab }) => settings_view(data, *tab),
        Some(Panel::Mods { online, selected }) => mods_view(data, *online, selected),
        Some(Panel::Saves { save_name, backups_open }) => saves_view(data, save_name, *backups_open),
        Some(Panel::Logs { .. }) => logs_view(data),
        Some(Panel::Console) => console_view(data),
        Some(Panel::Tuner(key)) => tuner_view(data, key),
        Some(Panel::Warp { region, map, room, point, layer, internal }) => {
            warp_view(data, *region, *map, *room, *point, *layer, *internal)
        }
        Some(Panel::Controller { port }) => controller_view(data, *port),
        Some(Panel::Achievements) => achievements_view(data),
        Some(Panel::EditorDev { tab, picking }) => editor_dev_view(data, *tab, picking),
        None => ZStack(Modifier::new().fill_max_size()).child(vec![]),
    };
    data.clamp_selection();
    view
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
    let view = menu_strip(data, tabs);
    data.clamp_selection();
    view
}

pub fn modal_view(modal: &Modal, data: &PanelData) -> View {
    dialog(data, modal)
}

impl From<Panel> for PanelAction {
    fn from(panel: Panel) -> Self {
        PanelAction::OpenPanel(panel)
    }
}

pub fn setting_name(key: &str) -> &'static str {
    options::row_for(key).map_or("Value", |row| row.label)
}
