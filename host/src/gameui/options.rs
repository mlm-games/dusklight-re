use super::*;
use crate::preferences::{self, DEFAULTS};
use std::sync::LazyLock;

static HELP: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../help.json")).unwrap());
const FPS: &[&str] = &["Off", "Top Left", "Top Right", "Bottom Left", "Bottom Right"];
const ACHIEVEMENTS: &str = "game.enableAchievementToasts";
const DEVICES: &str = "game.enableControllerToasts";

pub fn language(index: usize) -> &'static str {
    LANG_LABELS.get(index).copied().filter(|s| !s.is_empty()).unwrap_or("Unknown")
}

pub(super) fn row_for(key: &str) -> Option<&'static Row> {
    TABS.iter().flat_map(|tab| tab.sections).flat_map(|section| section.rows).find(|row| row.key == key)
}

fn tunable(key: &str) -> bool {
    matches!(key, "game.internalResolutionScale" | "game.shadowResolutionMultiplier" |
        "game.resampler" | "game.bloomMode" | "game.bloomMultiplier" |
        "game.depthOfFieldMode" | "game.enableTextureReplacements")
}

struct Choice {
    label: &'static str,
    active: bool,
    action: PanelAction,
}

fn choice_list(data: &PanelData, row: &Row) -> Vec<Choice> {
    let key = row.key;
    let current = setting_get(data, key).unwrap_or(&Value::Null);
    let choice = |label, value: Value| Choice {
        label, active: current == &value, action: PanelAction::SetSetting(key.into(), value),
    };
    match row.kind {
        Kind::Enum(_) if key == "backend.graphicsBackend" => preferences::backends()
            .map(|(id, label)| choice(label, json!(id))).collect(),
        Kind::Enum(_) if key == "game.language" => data.languages.iter()
            .map(|&id| choice(language(id), json!(id))).collect(),
        Kind::Enum(labels) => labels.iter().enumerate().map(|(i, &label)| choice(label, json!(i))).collect(),
        Kind::Bool => vec![choice("Off", json!(false)), choice("On", json!(true))],
        Kind::Special("fpsoverlay") => {
            let selected = if truthy(data, "game.enableFpsOverlay") {
                1 + setting_get(data, "game.fpsOverlayCorner").and_then(Value::as_u64).unwrap_or(0) as usize
            } else { 0 };
            FPS.iter().enumerate().map(|(index, &label)| {
                let mut values = preferences::Changes::new();
                values.insert("game.enableFpsOverlay".into(), json!(index != 0));
                if index != 0 {
                    values.insert("game.fpsOverlayCorner".into(), json!(index - 1));
                }
                Choice { label, active: index == selected, action: PanelAction::SetOptions(values) }
            }).collect()
        }
        _ => vec![],
    }
}

fn numeric_action(key: &str, value: i64, percent: bool) -> PanelAction {
    PanelAction::SetSetting(key.into(), if percent { json!(value as f64 / 100.) } else { json!(value) })
}

struct Control {
    label: String,
    press: PanelAction,
    adjust: Option<[PanelAction; 2]>,
    modified: bool,
}

fn control_for(data: &PanelData, row: &Row) -> Control {
    use PanelAction as A;
    let key = row.key;
    let value = setting_get(data, key).unwrap_or(&Value::Null);
    let mut modified = DEFAULTS.get(key).is_some_and(|default| value != default);
    if matches!(key, "backend.isoPath" | "backend.graphicsBackend" | "game.language" | "backend.cardFileType") {
        modified = data.initial.get(key).is_some_and(|initial| initial != value);
    }
    let mut adjust = None;
    let (label, mut press) = match row.kind {
        Kind::Int { min, max, step } | Kind::Percent { min, max, step } => {
            let percent = matches!(row.kind, Kind::Percent { .. });
            let n = if percent { (value.as_f64().unwrap_or(1.) * 100.).round() as i64 }
                else { value.as_i64().unwrap_or(min) }.clamp(min, max);
            let change = |v: i64| numeric_action(key, v.clamp(min, max), percent);
            adjust = Some([change(n - step), change(n + step)]);
            let label = match key {
                "game.internalResolutionScale" => {
                    let prefix = if n == 0 { "Auto".into() } else { format!("{n}×") };
                    match data.render_size {
                        (0, _) | (_, 0) => prefix,
                        (w, h) => format!("{prefix} ({w}×{h})"),
                    }
                }
                "game.shadowResolutionMultiplier" | "game.damageMultiplier" => format!("{n}×"),
                "video.uiScale" | "audio.masterVolume" | "audio.mainMusicVolume" => format!("{n}%"),
                _ if percent => format!("{n}%"),
                _ => n.to_string(),
            };
            (label, A::EditNumber(key, n, min, max, percent))
        }
        Kind::Bool | Kind::Enum(_) | Kind::Special("fpsoverlay") => {
            let choices = choice_list(data, row);
            let index = choices.iter().position(|opt| opt.active);
            let label = index.map(|i| choices[i].label).unwrap_or_else(|| {
                if key == "game.language" { language(value.as_u64().unwrap_or(0) as usize) } else { "Auto" }
            });
            let mut action = A::ChooseOption;
            if !choices.is_empty() {
                let last = choices.len() - 1;
                let index = index.unwrap_or(0);
                let (prev, next) = if matches!(row.kind, Kind::Bool) {
                    action = choices[1 - index].action.clone();
                    (1 - index, 1 - index)
                } else if tunable(key) {
                    (index.saturating_sub(1), (index + 1).min(last))
                } else {
                    ((index + last) % choices.len(), (index + 1) % choices.len())
                };
                adjust = Some([choices[prev].action.clone(), choices[next].action.clone()]);
            }
            if key == "fpsOverlay" { modified = truthy(data, "game.enableFpsOverlay"); }
            (label.to_owned(), action)
        }
        Kind::Special(id) => match id {
            "disc" => (value.as_str().and_then(|s| s.rsplit(['/', '\\']).next())
                .filter(|s| !s.is_empty()).unwrap_or("(none)").into(), A::DiscPick),
            "datafolder" => {
                modified = data.folder_pending;
                (data.folder_name.clone(), A::ChooseOption)
            }
            "savemanager" => ("›".into(), Panel::Saves { save_name: String::new(), backups_open: false }.into()),
            "fullscreen" => (String::new(), A::ToggleFullscreen),
            "restorewin" => (String::new(), A::RestoreWindowSize),
            "controller" => ("›".into(), Panel::Controller { port: 0, capturing: None }.into()),
            "touchlayout" => ("›".into(), A::EditTouchLayout),
            "opendata" => (String::new(), A::OpenDataFolder),
            "restarttomenu" => (String::new(), A::RestartToMenu),
            "notifications" => {
                let label = match (truthy(data, ACHIEVEMENTS), truthy(data, DEVICES)) {
                    (true, true) => "All",
                    (false, false) => "Off",
                    _ => "Some",
                };
                modified = label != "All";
                (label.into(), A::ChooseOption)
            }
            "sentry" => (if data.sentry_ok { "On" } else { "Off" }.into(), A::ToggleSentry),
            _ => unreachable!("unknown settings control {id}"),
        },
    };
    if tunable(key) && !data.prelaunch {
        press = Panel::Tuner(key).into();
    }
    Control { label, press, adjust, modified }
}

fn description(key: &str) -> Option<View> {
    HELP[key].as_str().map(|text| Text(text).font_family("Fira Sans").size(20.sp()).color(TEXT))
}

fn side_pane(data: &PanelData, row: &Row) -> Vec<View> {
    use PanelAction as A;
    let mut views = vec![];
    match row.kind {
        Kind::Special("notifications") => {
            for (name, enabled) in [("Select All", true), ("Select None", false)] {
                let changes = [ACHIEVEMENTS, DEVICES].map(|key| (key.to_string(), json!(enabled))).into_iter().collect();
                views.push(option_button(data, name, false, A::SetOptions(changes)));
            }
            views.push(section_title("Types"));
            for (name, key) in [("Achievements", ACHIEVEMENTS), ("Missing Device", DEVICES)] {
                let enabled = truthy(data, key);
                views.push(option_button(data, name, enabled, A::SetSetting(key.into(), json!(!enabled))));
            }
        }
        Kind::Special("datafolder") => {
            views.extend(description(row.key));
            views.push(Text(data.folder_path.clone()).font_family("Fira Sans").size(18.sp()).color(TEXT));
            views.push(option_button(data, "Open Data Folder", false, A::OpenDataFolder));
            views.push(option_button(data, "Change Data Folder", false, A::PickDataFolder));
            if !data.folder_default {
                views.push(option_button(data, "Reset to Default", false, A::ResetDataFolder));
            }
            views.push(Text("Data will be migrated automatically on restart.").font_family("Fira Sans").size(20.sp()).color(TEXT));
            return views;
        }
        Kind::Int { .. } | Kind::Percent { .. } => {
            let props = control_for(data, row);
            if let Some([minus, plus]) = props.adjust {
                views.push(option_button(data, "−", false, minus));
                views.push(option_button(data, &props.label, true, props.press));
                views.push(option_button(data, "+", false, plus));
            }
        }
        _ => {
            for choice in choice_list(data, row) {
                views.push(option_button(data, choice.label, choice.active, choice.action));
            }
        }
    }
    views.extend(description(row.key));
    if row.key == "video.enableVsync" && data.initial.get(row.key) != setting_get(data, row.key) {
        views.push(Text("Restart Dusklight to apply VSync.").font_family("Fira Sans").size(18.sp()).color(TEXT));
    }
    views
}

fn visible(data: &PanelData, row: &Row) -> bool {
    match row.key {
        "dataFolder" | "openDataFolder" => !cfg!(target_os = "android"),
        "crashReporting" => data.sentry_available,
        "game.enableDiscordPresence" => !cfg!(target_os = "android"),
        "restartToMenu" => !data.prelaunch,
        _ => true,
    }
}

fn disabled(data: &PanelData, row: &Row) -> bool {
    is_disabled(data, row.disabled) || match row.key {
        "game.language" => data.languages.len() <= 1,
        "game.touchTargeting" | "touchLayout" => !truthy(data, "game.enableTouchControls"),
        "game.pauseOnFocusLost" => data.speedrun,
        _ => false,
    }
}

pub(super) fn settings_view(data: &PanelData, tab_index: usize) -> View {
    let first = usize::from(!data.prelaunch);
    let index = tab_index.clamp(first, TABS.len() - 1);
    let tabs = TABS.iter().enumerate().skip(first).map(|(tab, info)| {
        (info.name, Panel::Settings { tab }.into())
    }).collect();
    let strip = tab_strip(data, index - first, tabs);
    let mut left = vec![];
    let mut available = vec![];
    for section in TABS[index].sections {
        if !section.title.is_empty() { left.push(section_title(section.title)); }
        for row in section.rows.iter().filter(|row| visible(data, row)) {
            let props = control_for(data, row);
            let disabled = disabled(data, row);
            if !disabled { available.push(row); }
            left.push(control(data, row.label.into(), props.label, disabled, props.modified, props.press, props.adjust));
        }
    }
    let index = data.selection().min(available.len().saturating_sub(1));
    let right = available.get(index).map_or_else(Vec::new, |row| side_pane(data, row));
    window(data, strip, panes(data, left, right))
}

pub(super) fn tuner_view(data: &PanelData, key: &str) -> View {
    let row = row_for(key).expect("registered graphics setting");
    let props = control_for(data, row);
    let [minus, plus] = props.adjust.expect("stepped graphics setting");
    let compact = data.dp_size.1 <= 800.;
    let pad = if data.dp_size.0 <= 768. { 16 } else if compact { 48 } else { 64 };
    let mut items = vec![stepper(data, row.label, props.label, minus, plus)];
    items.extend(description(key));
    items.push(Box(Modifier::new().fill_max_width().height(1.dp()).background(BORDER)));
    items.push(row_button("Back".into(), String::new(), false, data, PanelAction::ClosePanel));
    let body = Column(Modifier::new().width(data.dp_size.0.min(1216.).dp())
        .gap(if compact {16.dp()} else {24.dp()}).padding_values(PaddingValues {
            left: pad.dp(), right: pad.dp(), top: 24.dp(), bottom: 24.dp(),
        })).child(items);
    let gradient = repose_core::LinearGradient::vertical(Color(0,0,0,0), Color(21,22,16,242));
    let overlay = Box(Modifier::new().fill_max_width().min_height((data.dp_size.1 * if compact {0.38} else {0.45}).dp())
        .content_alignment(Alignment::BottomCenter).background_brush(gradient).alpha(data.window_alpha())).child(body);
    Box(Modifier::new().fill_max_size().content_alignment(Alignment::BottomCenter).clickable().focusable(false)).child(overlay)
}
