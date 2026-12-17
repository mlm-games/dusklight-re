use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use repose_core::input::{
    GamepadAxis, GamepadButton, PhysicalKey, PointerButton, PointerEvent, PointerEventKind,
    PointerKind,
};
use repose_core::runtime::Scheduler;
use repose_core::{Alignment, Modifier, View};
use console_host::{Runtime, abi, audio, input, nav};
use repose_render_wgpu::Callback;
use repose_ui::{Box, ViewExt, ZStack};
use web_time::Instant;

mod assets;
#[cfg(feature = "real-core")]
mod bridge;
mod preferences;
mod editor;
mod editor_items;
mod saves;
#[cfg(feature = "real-core")]
mod ffi_mirror;
#[cfg(feature = "real-core")]
mod game_api;
mod warp_table;
mod core;
mod disc;
mod gameui;
mod input_map;
mod launcher;
mod mods;
mod overlay;
mod touch;
mod settings;
mod storage;
mod touch_menu;
mod ui;
mod window_settings;

use core::{Core, default_core};

fn set_env(key: &str, value: &str) {
    // Callers run on the host main thread; other threads only read env at startup.
    unsafe { std::env::set_var(key, value) };
}

#[cfg(feature = "recko-shared")]
fn game_texture(device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2]) -> Option<(wgpu::Texture, bool)> {
    recko_gxapi::recko_gx_set_output_size(size[0], size[1]);
    recko_gxapi::recko_gx_set_external_device(device.clone(), queue.clone());
    recko_gxapi::recko_gx_display_texture().map(|texture| (texture, recko_gxapi::recko_gx_viewport_fit()))
}

enum FilePickKind {
    DataFolder,
    ModInstall,
    SaveImport,
}

fn binding_button(button: GamepadButton) -> i32 {
    match button {
        GamepadButton::South => 0,
        GamepadButton::East => 1,
        GamepadButton::West => 2,
        GamepadButton::North => 3,
        GamepadButton::Select => 4,
        GamepadButton::Start => 6,
        GamepadButton::LeftStick => 7,
        GamepadButton::RightStick => 8,
        GamepadButton::LeftShoulder => 9,
        GamepadButton::RightShoulder => 10,
        GamepadButton::DPadUp => 11,
        GamepadButton::DPadDown => 12,
        GamepadButton::DPadLeft => 13,
        GamepadButton::DPadRight => 14,
    }
}

fn binding_pressed(pad: &repose_core::input::GamepadPad, button: i64) -> bool {
    let mapping = match button {
        0 => GamepadButton::South,
        1 => GamepadButton::East,
        2 => GamepadButton::West,
        3 => GamepadButton::North,
        4 => GamepadButton::Select,
        6 => GamepadButton::Start,
        7 => GamepadButton::LeftStick,
        8 => GamepadButton::RightStick,
        9 => GamepadButton::LeftShoulder,
        10 => GamepadButton::RightShoulder,
        11 => GamepadButton::DPadUp,
        12 => GamepadButton::DPadDown,
        13 => GamepadButton::DPadLeft,
        14 => GamepadButton::DPadRight,
        _ => return false,
    };
    pad.button(mapping)
}

static RETURN_TO_PRELAUNCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "real-core")]
fn return_to_prelaunch() {
    RETURN_TO_PRELAUNCH.store(true, std::sync::atomic::Ordering::Release);
    repose_core::request_frame();
}

fn take_return_to_prelaunch() -> bool {
    RETURN_TO_PRELAUNCH.swap(false, std::sync::atomic::Ordering::AcqRel)
}



struct TouchEvent {
    id: u64,
    kind: PointerEventKind,
    position: repose_core::Vec2,
}

struct Host {
    core: Box<dyn Core>,
    runtime: Runtime,
    overlay: overlay::Overlay,
    intro_started_at: Option<Instant>,
    rate_clock: Instant,
    rate_frames: u32,
    rate_ticks_prev: u64,
    frame_no: u64,
    ticks: u64,
    input: abi::HostInput,
    prelaunch: bool,
    core_initialized: bool,
    pending_size: (u32, u32),
    ui_assets: Option<ui::Assets>,
    ui_state: ui::State,
    prev_keys: HashSet<PhysicalKey>,
    prev_pad: HashSet<GamepadButton>,
    key_repeat: nav::Repeat,
    pad_repeat: nav::Repeat,
    panel_stack: Vec<gameui::Panel>,
    touch_menu: Rc<RefCell<touch_menu::TouchMenuTap>>,
    touch_fifo: Option<std::fs::File>,
    injected_pad: HashSet<GamepadButton>,
    injected_axes: std::collections::HashMap<GamepadAxis, f32>,
    pending_axis: i8,
    touch_menu_pending: Rc<Cell<usize>>,
    touches: Rc<RefCell<Vec<TouchEvent>>>,
    back_request: Rc<Cell<bool>>,
    back_available: Rc<Cell<bool>>,
    controls: touch::Controls,
    launcher: launcher::Launcher,
    mods: mods::Manager,
    input_mapper: input_map::Mapper,
    touch_buffer: Vec<u8>,
    disc_pick_rx: Option<std::sync::mpsc::Receiver<Result<disc::DiscMsg, String>>>,
    file_pick_rx: Option<(std::sync::mpsc::Receiver<disc::PickResult>, FilePickKind)>,
    save_export_rx: Option<std::sync::mpsc::Receiver<Result<bool, String>>>,
    panel_data: gameui::PanelData,
    display_scale: f32,
    editor: Option<touch::EditorState>,
    applied_scale: u32,
    last_aspect_sent: i32,
    saved_settings: settings::HostSettings,
    fullscreen: Option<bool>,
    #[cfg(all(target_os = "android", feature = "real-core"))]
    presentation_fps: Option<f32>,
}

impl Host {
    fn new(width: u32, height: u32) -> Self {
        let core = default_core();
        #[cfg(feature = "recko-shared")]
        {
            recko_gxapi::recko_gx_require_external_device();
        }
        let loaded_settings = settings::load();
        let now = Instant::now();
        let mut host = Self {
            core: Box::new(core),
            #[cfg(feature = "recko-shared")]
            runtime: Runtime::new(Some(game_texture)),
            #[cfg(not(feature = "recko-shared"))]
            runtime: Runtime::new(None),
            overlay: overlay::Overlay::default(),
            intro_started_at: None,
            rate_clock: now,
            rate_frames: 0,
            rate_ticks_prev: 0,
            frame_no: 0,
            ticks: 0,
            input: abi::HostInput::default(),
            core_initialized: false,
            pending_size: (width, height),
            prelaunch: true,
            ui_assets: None,
            ui_state: ui::State::default(),
            prev_keys: HashSet::new(),
            prev_pad: HashSet::new(),
            key_repeat: Default::default(),
            pad_repeat: Default::default(),
            panel_stack: Vec::new(),
            touch_menu: Rc::default(),
            touch_fifo: std::env::var_os("DUSK_TOUCH_FIFO")
                .and_then(|path| {
                    use std::os::unix::fs::OpenOptionsExt;
                    std::fs::OpenOptions::new()
                        .read(true)
                        .custom_flags(0x800)
                        .open(path)
                        .ok()
                }),
            injected_pad: HashSet::new(),
            injected_axes: std::collections::HashMap::new(),
            pending_axis: 0,
            touch_menu_pending: Rc::default(),
            touches: Rc::default(),
            back_request: Rc::default(),
            back_available: Rc::default(),
            controls: touch::Controls::default(),
            launcher: launcher::Launcher::default(),
            mods: mods::Manager::default(),
            input_mapper: input_map::Mapper::new(),
            touch_buffer: Vec::new(),
            disc_pick_rx: None,
            file_pick_rx: None,
            save_export_rx: None,
            panel_data: gameui::PanelData::default(),
            display_scale: 0.0,
            editor: None,
            applied_scale: 0,
            last_aspect_sent: -99,
            saved_settings: loaded_settings,
            fullscreen: None,
            #[cfg(all(target_os = "android", feature = "real-core"))]
            presentation_fps: None,
        };
        host.load_launch_state();
        host
    }

    /// The window size the core was last told to render at.
    fn width(&self) -> u32 {
        self.core.size().0
    }

    fn height(&self) -> u32 {
        self.core.size().1
    }

    fn resize(&mut self, width: u32, height: u32) {
        if !self.core_initialized {
            self.pending_size = (width, height);
            return;
        }
        self.core.resize(width, height);
    }

    fn stop_game(&mut self) {
        self.cancel_mod_requests();
        if std::mem::take(&mut self.core_initialized) {
            self.input_mapper.rumble(0, 0, 0, 0);
            self.core.set_touch_layout(None);
            self.runtime.shutdown(self.core.as_mut());
        }
        self.prelaunch = true;
        self.launcher.active = None;
    }

    fn advance(&mut self, sched: &mut Scheduler) {
        if (sched.scale - self.display_scale).abs() > 0.001 {
            self.display_scale = sched.scale;
            set_env("DUSK_HOST_DISPLAY_SCALE", &sched.scale.to_string());
        }
        if self.back_request.replace(false) {
            self.handle_back_request();
        }
        self.back_available.set(self.can_handle_back());
        if crate::take_return_to_prelaunch() {
            self.return_to_prelaunch_ui();
        }
        if self.core_initialized && self.core.finished() {
            self.stop_game();
            repame_shell::Quit::default().request();
            return;
        }
        let now = Instant::now();
        #[cfg(feature = "recko-shared")]
        let ready = recko_gxapi::recko_gx_has_external_device();
        #[cfg(not(feature = "recko-shared"))]
        let ready = true;
        if !self.core_initialized && !self.prelaunch && ready
            && let Some(disc) = &self.launcher.active
        {
            self.core.init(self.pending_size.0, self.pending_size.1, disc);
            self.core_initialized = true;
        }
        let force_focus = std::env::var_os("DUSK_IGNORE_FOCUS").is_some();
        #[cfg(all(target_os = "android", feature = "real-core"))]
        console_host::android::snapshot(&mut sched.gamepads);
        self.input_mapper.set_devices(&sched.gamepads);
        self.read_touch_fifo(sched);
        let was_blocked = self.blocks_game();
        if self.panel_data.finished_close() {
            if self.panel_data.panel.is_some() {
                self.panel_data.panel = self.panel_stack.pop();
            } else {
                self.panel_data.menu_open = false;
            }
        }
        if !self.prelaunch
            && self.editor.is_none()
            && self.panel_data.panel.is_none()
            && self.panel_data.modal.is_none()
        {
            let points = sched.touch_points.clone();
            if self
                .touch_menu
                .borrow_mut()
                .sync_points(&points, ui::density(sched), Instant::now())
            {
                self.act(ui::Action::Menu);
            }
        }
        self.poll_disc_pick();
        self.poll_file_picks();
        self.poll_mods();
        self.process_panel_action();
        self.poll_panels(sched);

        {
            let open = self.panel_data.panel.is_some() || self.panel_data.modal.is_some();
            let mut panel = self.ui_state.panel.borrow_mut();
            let wanted = if open { "panel" } else { "" };
            if panel.as_str() != wanted {
                *panel = wanted.to_string();
            }
        }
        self.ui_state.focused.set(sched.window_focused);
        self.update_nav(sched);
        self.process_panel_action();
        self.apply_settings(sched);
        let window_active = sched.window_focused || force_focus;
        let focus_pause = !window_active && self.setting_bool("game.pauseOnFocusLost");
        let background_input = !focus_pause && self.setting_bool("game.allowBackgroundInput");
        let focused = window_active || background_input;
        if self.core_initialized {
            self.core.pause(focus_pause || audio::paused() || self.prelaunch);
            #[cfg(feature = "real-core")]
            if let Some((low, high, duration)) = bridge::take_rumble() {
                self.input_mapper.rumble(0, low, high, if focused && !audio::paused() { duration } else { 0 });
            }
        }
        let blocked = self.blocks_game() || !focused;
        let mapped = if self.core_initialized {
            self.input_mapper.evaluate(sched)
        } else {
            [None, None, None, None]
        };
        self.input = self.runtime.sample_pad(sched, force_focus || background_input, mapped[0].as_ref());
        input::apply_injected_pad(&mut self.input, &self.injected_pad);
        if !blocked {
            if let Some(&x) = self.injected_axes.get(&GamepadAxis::LeftStickX) {
                self.input.stick_x = console_input::axis_f32_to_i8(x);
            }
            if let Some(&y) = self.injected_axes.get(&GamepadAxis::LeftStickY) {
                self.input.stick_y = console_input::axis_f32_to_i8(-y);
            }
        }
        self.drain_touches(sched, window_active);
        let accepted = self.runtime.accept_input(&mut self.input, blocked || was_blocked);
        if self.core_initialized {
            let mut pads = mapped;
            if !accepted {
                pads = [None, None, None, None];
            }
            self.core.set_virtual_pads(&pads);
        }
        if accepted {
            self.core.gestures(std::mem::take(&mut self.controls.gestures));
        } else {
            self.controls.gestures = Default::default();
        }
        if self.core_initialized {
            let (pressed, available) = self.action_bindings(sched, !accepted);
            self.core.action_bindings(&pressed, &available);
            if window_active && !blocked && !self.blocks_game()
                && !self.core.touch_context().menu
                && (self.setting_bool("game.enableMouseAim") || self.setting_bool("game.enableMouseCamera"))
            {
                sched.cursor_grab = repose_core::CursorGrabMode::Locked;
            }
        }
        if self.core_initialized && !blocked {
            let snap = self.ui_state.touch_snap.get();
            for which in 0..4u32 {
                if snap.show_icon[which as usize] {
                    let rev = snap.icon_rev[which as usize];
                    let cached = self
                        .ui_state
                        .icons
                        .borrow()
                        .get(&which)
                        .map(|(r, _, _, _)| *r);
                    if cached != Some(rev)
                        && let Some((r, w, h, rgba)) = self.core.touch_icon(which)
                    {
                        self.ui_state.icons.borrow_mut().insert(which, (r, w, h, rgba));
                    }
                }
            }
        }
        if self.core_initialized {
            let pad = self.assigned_pad(sched, 0);
            self.runtime.tick(self.core.as_mut(), &self.input, pad);
            self.ticks += 1;
        }

        self.frame_no += 1;
        if self.core_initialized {
            self.overlay.update();
        }
        let rate_since = now.duration_since(self.rate_clock);
        if rate_since >= Duration::from_secs(1) {
            if let Ok(path) = std::env::var("DUSK_RATE_LOG") {
                use std::io::Write;
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                {
                    let _ = writeln!(
                        file,
                        "wall={:.3} elapsed={:.3} frames={} sims={}",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs_f64(),
                        rate_since.as_secs_f64(),
                        self.rate_frames + 1,
                        self.ticks - self.rate_ticks_prev
                    );
                }
            }
            self.rate_clock = now;
            self.rate_frames = 0;
            self.rate_ticks_prev = self.ticks;
        } else {
            self.rate_frames += 1;
        }
    }

    fn blocks_game(&self) -> bool {
        audio::paused() || self.prelaunch || !self.core_initialized || self.editor.is_some()
            || self.panel_data.panel.is_some() || self.panel_data.menu_open || self.panel_data.modal.is_some()
    }

    fn action_bindings(&self, sched: &Scheduler, blocked: bool) -> ([u16; 4], [u16; 4]) {
        const KEYS: [&str; 6] = [
            "actionBindings.firstPersonCamera_port",
            "actionBindings.callMidna_port",
            "actionBindings.openMapScreen_port",
            "actionBindings.toggleMinimap_port",
            "actionBindings.openDusklightMenu_port",
            "actionBindings.turboButton_port",
        ];
        let mut pressed = [0u16; 4];
        let mut available = [0u16; 4];
        for port in 0..4 {
            for (action, prefix) in KEYS.iter().enumerate() {
                let key = format!("{prefix}{port}");
                let Some(button) = self.panel_data.settings.as_ref().and_then(|s| s[&key].as_i64()) else { continue };
                if !self.input_mapper.action_bound(port, button) { continue; }
                available[port] |= 1 << action;
                if blocked { continue; }
                if self.input_mapper.action_pressed(port, button, sched) {
                    pressed[port] |= 1 << action;
                }
            }
        }
        (pressed, available)
    }

    fn return_to_prelaunch_ui(&mut self) {
        self.editor = None;
        self.panel_stack.clear();
        self.panel_data.modal = None;
        self.panel_data.panel = None;
        self.panel_data.menu_open = false;
        self.panel_data.controller_capture = None;
        self.panel_data.controller_capture_armed = false;
        self.panel_data.save_import = None;
        self.panel_data.number = None;
        self.prelaunch = true;
        self.intro_started_at = None;
        self.launcher.configured = preferences::snapshot();
        self.refresh_preferences();
    }

    fn can_handle_back(&self) -> bool {
        self.panel_data.modal.is_some()
            || self.editor.is_some()
            || self.launcher.verification.is_some()
            || self.panel_data.panel.is_some()
            || self.panel_data.menu_open
            || self.panel_data.text_focused.get()
    }

    fn handle_back_request(&mut self) {
        if !self.can_handle_back() {
            return;
        }
        if self.panel_data.controller_capture.is_some() {
            self.panel_data.controller_capture = None;
            self.panel_data.controller_capture_armed = false;
        } else if let Some(gameui::Panel::Controller { capturing, .. }) =
            self.panel_data.panel.as_mut()
            && capturing.is_some()
        {
            *capturing = None;
        } else if self.panel_data.text_focused.get() {
            self.end_editing();
        } else {
            self.act(ui::Action::Close);
        }
    }

    fn drain_touches(&mut self, sched: &Scheduler, focused: bool) {
        let blocked = !focused || self.blocks_game();
        let scale = ui::density(sched);
        let width = sched.size.0.max(1) as f32 / scale;
        let height = sched.size.1.max(1) as f32 / scale;
        if blocked {
            self.controls.reset();
            if (!focused || self.panel_data.modal.is_some()) && let Some(editor) = &mut self.editor {
                editor.cancel_drag();
            }
        } else {
            let mut snap = self.core.touch_snapshot().unwrap_or_default();
            snap.visible &= self.setting_bool("game.enableTouchControls");
            let mode = self.setting_i64("game.touchTargeting");
            self.controls.prepare(snap, self.core.touch_context(), width, height, mode);
        }
        let now = Instant::now();
        let touches = self.touches.clone();
        for TouchEvent { id, kind, position } in touches.borrow_mut().drain(..) {
            if let Some(editor) = &mut self.editor && focused && self.panel_data.modal.is_none() {
                editor.event(id, kind, [position.x / scale, position.y / scale], width, height);
            } else if !blocked {
                self.controls.event(id, kind, glam::Vec2::new(position.x, position.y), scale, now);
            }
        }
        if !blocked {
            let pad = self.controls.sample(now);
            input::merge_touch(&mut self.input, &pad);
        }
        if self.core_initialized {
            let enabled = !blocked && self.setting_bool("game.enableTouchControls");
            self.core.set_touch_layout(enabled.then_some(&self.controls.snapshot));
        }
        self.ui_state.touch_snap.set(self.controls.snapshot);
    }

    fn read_touch_fifo(&mut self, sched: &mut Scheduler) {
        use std::io::Read;
        let Some(file) = self.touch_fifo.as_mut() else {
            return;
        };
        self.touch_buffer.clear();
        let _ = file.read_to_end(&mut self.touch_buffer);
        for line in self.touch_buffer.split(|&byte| byte == b'\n') {
            let line = String::from_utf8_lossy(line);
            let mut fields = line.split_whitespace();
            let Some(kind) = fields.next() else {
                continue;
            };
            if kind == "axis" {
                let (Some(axis), Some(value)) = (
                    fields.next(),
                    fields.next().and_then(|value| value.parse::<f32>().ok()),
                ) else {
                    continue;
                };
                let axis = match axis {
                    "leftx" => Some(GamepadAxis::LeftStickX),
                    "lefty" => Some(GamepadAxis::LeftStickY),
                    _ => None,
                };
                if let Some(axis) = axis {
                    let value = value.clamp(-1.0, 1.0);
                    self.injected_axes.insert(axis, value);
                    if axis == GamepadAxis::LeftStickY && value.abs() > 0.5 {
                        self.pending_axis = if value > 0.0 { 1 } else { -1 };
                    }
                }
                continue;
            }
            if kind == "pad" {
                let (Some(button), Some(down)) = (
                    fields.next(),
                    fields.next().and_then(|value| value.parse::<u8>().ok()),
                ) else {
                    continue;
                };
                let button = match button {
                    "dpdown" => Some(GamepadButton::DPadDown),
                    "dpup" => Some(GamepadButton::DPadUp),
                    "south" => Some(GamepadButton::South),
                    "east" => Some(GamepadButton::East),
                    "select" => Some(GamepadButton::Select),
                    "rightshoulder" => Some(GamepadButton::RightShoulder),
                    "start" => Some(GamepadButton::Start),
                    _ => None,
                };
                if let Some(button) = button {
                    if down == 1 {
                        self.injected_pad.insert(button);
                    } else {
                        self.injected_pad.remove(&button);
                    }
                }
                continue;
            }
            let (Some(id), Some(x), Some(y)) = (
                fields.next().and_then(|value| value.parse::<u64>().ok()),
                fields.next().and_then(|value| value.parse::<f32>().ok()),
                fields.next().and_then(|value| value.parse::<f32>().ok()),
            ) else {
                continue;
            };
            let event = match kind {
                "d" => PointerEventKind::Down(PointerButton::Primary),
                "m" => PointerEventKind::Move,
                "u" => PointerEventKind::Up(PointerButton::Primary),
                "c" => PointerEventKind::Cancel,
                _ => continue,
            };
            let x = x * sched.size.0 as f32;
            let y = y * sched.size.1 as f32;
            let position = repose_core::Vec2 { x, y };
            if !self.prelaunch || self.editor.is_some() {
                self.touches.borrow_mut().push(TouchEvent { id, kind: event, position });
                continue;
            }
            let mut tracker = self.touch_menu.borrow_mut();
            let hit = |point: repose_core::Vec2| {
                self.ui_state.button_hit(repose_core::Vec2 {
                    x: point.x / sched.scale,
                    y: point.y / sched.scale,
                })
            };
            if kind == "u"
                && self.ui_state.panel.borrow().is_empty()
                && let Some(start) = tracker.single_tap_start(id, position, sched.scale)
                && let Some(index) = hit(start)
                && hit(position) == Some(index)
            {
                self.ui_state.activation.set(Some(ui::LAUNCHER_ACTIONS[index]));
            }
            if tracker.event(id, event, position, sched.scale, Instant::now()) {
                self.touch_menu_pending.set(self.touch_menu_pending.get() + 1);
            }
        }
    }

    fn update_nav(&mut self, sched: &Scheduler) {
        let held = &sched.held_keys;
        let nav_port = match self.panel_data.panel {
            Some(gameui::Panel::Controller { port, .. }) => port,
            _ => 0,
        };
        let pad = self.assigned_pad(sched, nav_port).or_else(|| sched.gamepads.first());
        let synthetic_pad;
        let pad = if self.injected_pad.is_empty() && self.injected_axes.is_empty() {
            pad
        } else {
            let mut fake = repose_core::input::GamepadPad {
                id: u32::MAX,
                name: "Dusklight harness pad".to_string(),
                vendor_id: 0,
                product_id: 0,
                pressed: self.injected_pad.clone(),
                axes: self.injected_axes.clone(),
            };
            if let Some(real) = pad {
                fake.pressed.extend(real.pressed.iter().copied());
                fake.axes = real.axes.clone();
                fake.axes.extend(self.injected_axes.clone());
            }
            synthetic_pad = fake;
            Some(&synthetic_pad)
        };
        let now = Instant::now();
        let mut actions = nav::keyboard_actions(held, &self.prev_keys);
        actions.extend(nav::pad_actions(pad, &self.prev_pad));
        let menu_bind = self.panel_data.settings.as_ref().and_then(|s| s["actionBindings.openDusklightMenu_port0"].as_i64()).unwrap_or(-1);
        let bound_menu = if self.input_mapper.keyboard_active(0) {
            held.difference(&self.prev_keys)
                .any(|key| input_map::scancode_from_physical(*key) as i64 == menu_bind)
        } else {
            let pad = self.assigned_pad(sched, 0).or(pad);
            pad.is_some_and(|pad| pad.pressed.iter().any(|b| binding_button(*b) as i64 == menu_bind && !self.prev_pad.contains(b)))
        };
        if self.touch_menu_pending.replace(0) > 0 || bound_menu {
            actions = vec![nav::NavAction::Menu];
        }
        let key_step = self.key_repeat.update(nav::key_direction(held), true, now);
        let pad_step = self.pad_repeat.update(nav::pad_direction(pad), false, now);
        let injected = std::mem::take(&mut self.pending_axis);
        if actions.is_empty() {
            actions.extend(key_step.or(pad_step).or_else(|| (injected != 0).then_some(nav::NavAction::Focus(injected))));
        }
        if self.panel_data.closing() || (!sched.window_focused && std::env::var_os("DUSK_IGNORE_FOCUS").is_none()) {
            actions.clear();
            self.ui_state.activation.take();
        } else if self.panel_data.text_focused.get() {
            if actions.contains(&nav::NavAction::Back) { self.end_editing(); }
            actions.clear();
        } else if let Some(capture) = self.panel_data.controller_capture {
            self.handle_controller_capture(sched, capture);
            actions.clear();
        } else if let Some(gameui::Panel::Controller { port, capturing: Some(index) }) = self.panel_data.panel
            && self.panel_data.modal.is_none()
        {
            let cancel = held.contains(&PhysicalKey::Escape);
            if !cancel && !self.panel_data.controller_capture_armed {
                self.panel_data.controller_capture_armed = self.capture_neutral(sched, port);
                self.prev_keys = held.clone();
                self.prev_pad = pad.map(|p| p.pressed.clone()).unwrap_or_default();
                return;
            }
            let mut captured = None;
            if !cancel && self.input_mapper.keyboard_active(port) {
                captured = held
                    .difference(&self.prev_keys)
                    .filter(|key| **key != PhysicalKey::Escape)
                    .map(|key| input_map::scancode_from_physical(*key))
                    .find(|scancode| *scancode > 0);
            } else if !cancel {
                let pad = self.assigned_pad(sched, port).or(pad);
                captured = pad.and_then(|pad| {
                    pad.pressed
                        .difference(&self.prev_pad)
                        .copied()
                        .map(binding_button)
                        .min()
                });
            }
            if !cancel && let Some(button) = captured && let Some(key) = preferences::binding_key(port, index) {
                self.apply_setting(&key, serde_json::json!(button));
            }
            if cancel || captured.is_some() {
                self.panel_data.controller_capture_armed = false;
                self.panel_data.panel = Some(gameui::Panel::Controller { port, capturing: None });
            }
            actions.clear();
        }
        if let Some(action) = actions.first() {
            self.nav(*action);
        }
        if let Some(action) = self.ui_state.activation.take()
            && self.panel_data.modal.is_none()
            && (self.editor.is_some() || self.panel_data.panel.is_none())
        {
            self.act(action);
        }
        self.prev_keys = held.clone();
        self.prev_pad = pad.map(|p| p.pressed.clone()).unwrap_or_default();
    }

    fn assigned_pad<'a>(
        &self,
        sched: &'a Scheduler,
        port: usize,
    ) -> Option<&'a repose_core::input::GamepadPad> {
        let id = self.input_mapper.device_for_port(port)?.id;
        sched.gamepads.iter().find(|pad| pad.id == id)
    }

    fn capture_neutral(&self, sched: &Scheduler, port: usize) -> bool {
        if !sched.held_keys.is_empty()
            || sched.mouse_primary
            || sched.mouse_secondary
            || sched.mouse_middle
        {
            return false;
        }
        let pad = self.assigned_pad(sched, port).or_else(|| sched.gamepads.first());
        pad.is_none_or(|pad| {
            pad.pressed.is_empty() && pad.axes.values().all(|value| value.abs() < 0.4)
        })
    }

    fn handle_controller_capture(&mut self, sched: &Scheduler, capture: gameui::CaptureTarget) {
        let port = match capture {
            gameui::CaptureTarget::KeyButton(port, _)
            | gameui::CaptureTarget::KeyAxis(port, _)
            | gameui::CaptureTarget::PadButton(port, _)
            | gameui::CaptureTarget::PadAxis(port, _) => port,
        };
        if sched.held_keys.contains(&PhysicalKey::Escape) {
            self.panel_data.controller_capture = None;
            self.panel_data.controller_capture_armed = false;
            return;
        }
        if !self.panel_data.controller_capture_armed {
            if self.capture_neutral(sched, port) {
                self.panel_data.controller_capture_armed = true;
            }
            return;
        }
        let new_keys: Vec<PhysicalKey> = sched
            .held_keys
            .difference(&self.prev_keys)
            .copied()
            .collect();
        let mut success = None;
        match capture {
            gameui::CaptureTarget::KeyButton(port, button) => {
                if let Some(scancode) = new_keys
                    .iter()
                    .map(|key| input_map::scancode_from_physical(*key))
                    .find(|scancode| *scancode > 0)
                {
                    success = Some(self.input_mapper.set_keyboard_button(port, button, scancode));
                }
            }
            gameui::CaptureTarget::KeyAxis(port, axis) => {
                if let Some(scancode) = new_keys
                    .iter()
                    .map(|key| input_map::scancode_from_physical(*key))
                    .find(|scancode| *scancode > 0)
                {
                    success = Some(self.input_mapper.set_keyboard_axis(port, axis, scancode));
                }
            }
            gameui::CaptureTarget::PadButton(port, button) => {
                if let Some(pad) = self.assigned_pad(sched, port).or_else(|| sched.gamepads.first()) {
                    if let Some(pressed) = pad
                        .pressed
                        .difference(&self.prev_pad)
                        .copied()
                        .find_map(input_map::sdl_button_for_repose)
                    {
                        success = Some(self.input_mapper.update_device_mapping(port, |mapping| {
                            mapping.set_button(button, pressed);
                        }));
                    }
                }
            }
            gameui::CaptureTarget::PadAxis(port, axis) => {
                if let Some(pad) = self.assigned_pad(sched, port).or_else(|| sched.gamepads.first()) {
                    if let Some(pressed) = pad
                        .pressed
                        .difference(&self.prev_pad)
                        .copied()
                        .find_map(input_map::sdl_button_for_repose)
                    {
                        success = Some(self.input_mapper.update_device_mapping(port, |mapping| {
                            mapping.set_axis(axis, -1, 1, pressed as i32);
                        }));
                    } else {
                        let axes = [
                            (0i32, pad.axis(GamepadAxis::LeftStickX)),
                            (1, -pad.axis(GamepadAxis::LeftStickY)),
                            (2, pad.axis(GamepadAxis::RightStickX)),
                            (3, -pad.axis(GamepadAxis::RightStickY)),
                            (4, pad.axis(GamepadAxis::LeftTrigger)),
                            (5, pad.axis(GamepadAxis::RightTrigger)),
                        ];
                        if let Some((native_axis, value)) =
                            axes.into_iter().find(|(_, value)| value.abs() > 0.6)
                        {
                            let sign = if value > 0.0 { 1 } else { -1 };
                            success = Some(self.input_mapper.update_device_mapping(port, |mapping| {
                                mapping.set_axis(axis, native_axis, sign, -1);
                            }));
                        }
                    }
                }
            }
        }
        if let Some(ok) = success {
            self.panel_data.controller_capture = None;
            self.panel_data.controller_capture_armed = false;
            if !ok {
                self.notice("Controller Settings", "Could not save the controller binding.");
            } else {
                self.sync_controller_panel(sched);
            }
        }
    }

    fn sync_controller_panel(&mut self, sched: &Scheduler) {
        self.input_mapper.set_devices(&sched.gamepads);
        if matches!(self.panel_data.panel, Some(gameui::Panel::Controller { .. })) {
            self.panel_data.controllers = self.input_mapper.snapshot();
        }
    }

    fn adjust_controller(&mut self, port: usize, number: gameui::ControllerNumber, delta: i32) {
        let adjust = |raw: u16| -> u16 {
            let percent = ((raw as f32 * 100.0 / 32767.0) + 0.5) as i32;
            let percent = (percent + delta).clamp(0, 100);
            ((percent as f32 / 100.0) * 32767.0) as u16
        };
        let ok = self.input_mapper.update_device_mapping(port, |mapping| {
            match number {
                gameui::ControllerNumber::StickDeadzone => {
                    mapping.dead_zones.stick_dead_zone = adjust(mapping.dead_zones.stick_dead_zone);
                }
                gameui::ControllerNumber::SubstickDeadzone => {
                    mapping.dead_zones.substick_dead_zone = adjust(mapping.dead_zones.substick_dead_zone);
                }
                gameui::ControllerNumber::LeftTrigger => {
                    mapping.dead_zones.left_trigger_activation_zone =
                        adjust(mapping.dead_zones.left_trigger_activation_zone);
                }
                gameui::ControllerNumber::RightTrigger => {
                    mapping.dead_zones.right_trigger_activation_zone =
                        adjust(mapping.dead_zones.right_trigger_activation_zone);
                }
                gameui::ControllerNumber::RumbleLow => {
                    mapping.rumble_low = adjust(mapping.rumble_low);
                }
                gameui::ControllerNumber::RumbleHigh => {
                    mapping.rumble_high = adjust(mapping.rumble_high);
                }
            }
        });
        if !ok {
            self.notice("Controller Settings", "Could not save the controller settings.");
        }
    }

    fn start_disc_pick(&mut self) {
        if self.disc_pick_rx.is_some() || self.launcher.verification.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.cancel_verification();
        self.disc_pick_rx = Some(rx);
        disc::spawn_picker(tx);
    }

    fn apply_settings(&mut self, sched: &mut Scheduler) {
        #[cfg(all(target_os = "android", feature = "real-core"))]
        {
            let fps = f32::from_bits(bridge::PREFERRED_FPS.load(std::sync::atomic::Ordering::Relaxed));
            let cap = (!self.blocks_game() && fps > 0.).then_some(fps);
            if cap != self.presentation_fps {
                repose_platform::android::set_max_fps(cap);
                self.presentation_fps = cap;
            }
        }
        let fullscreen = self.setting_bool("video.enableFullscreen");
        if self.fullscreen != Some(fullscreen) {
            if !cfg!(target_os = "android") { sched.request_fullscreen(fullscreen); }
            self.fullscreen = Some(fullscreen);
        }
        let current = settings::HostSettings {
            scale_mode: self.ui_state.render_scale.get(),
            aspect: self.ui_state.aspect.get(),
        };
        if current.scale_mode != self.saved_settings.scale_mode
            || current.aspect != self.saved_settings.aspect
        {
            settings::save(&current);
            self.saved_settings = current;
        }
        #[cfg(feature = "recko-shared")]
        {
            let screen_h = self.runtime.screen_size().1;
            let desired = settings::desired_scale(current.scale_mode, screen_h);
            if desired != self.applied_scale {
                recko_gxapi::recko_gx_set_efb_scale(desired);
                self.applied_scale = desired;
            }
            let mapped = match current.aspect {
                settings::ASPECT_FIT => 1,
                settings::ASPECT_FILL => 0,
                _ => -1,
            };
            if mapped != self.last_aspect_sent {
                recko_gxapi::recko_gx_set_viewport_fit_override(match current.aspect {
                    settings::ASPECT_FIT => Some(true),
                    settings::ASPECT_FILL => Some(false),
                    _ => None,
                });
                self.last_aspect_sent = mapped;
            }
        }
    }

    fn poll_file_picks(&mut self) {
        use std::sync::mpsc::TryRecvError;
        if let Some(rx) = self.save_export_rx.as_ref() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.notice("Export Failed", "The file picker closed unexpectedly."),
                Ok(Ok(true)) => self.notice("Save Files", "Export complete."),
                Ok(Ok(false)) => {}
                Ok(Err(e)) => self.notice("Export Failed", e),
            }
            self.save_export_rx = None;
        }
        let Some((rx, kind)) = self.file_pick_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(Some(path))) => {
                match kind {
                    FilePickKind::DataFolder => {
                        if let Err(err) = storage::configure(&mut self.panel_data, Some(path)) {
                            self.notice("Data Folder Not Changed", err.to_string());
                        } else {
                            self.refresh_preferences();
                        }
                    }
                    FilePickKind::ModInstall => {
                        ui::log_control(&format!("mod install {}", path.display()));
                        self.queue_local_mod(&path);
                    }
                    FilePickKind::SaveImport => {
                        self.prepare_save_import(path);
                    }
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => self.notice("File Picker", e),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.notice("File Picker", "The picker closed unexpectedly."),
        }
        self.file_pick_rx = None;
    }

    fn start_file_pick(&mut self, kind: FilePickKind) {
        if self.file_pick_rx.is_some() || self.save_export_rx.is_some() {
            return;
        }
        let extensions = match &kind {
            FilePickKind::DataFolder => {
                let (tx, rx) = std::sync::mpsc::channel();
                self.file_pick_rx = Some((rx, kind));
                disc::spawn_directory_pick(tx);
                return;
            }
            FilePickKind::ModInstall => vec!["dusk".into()],
            FilePickKind::SaveImport => vec!["gci".to_string(), "raw".to_string(), "dusksave".to_string()],
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.file_pick_rx = Some((rx, kind));
        disc::spawn_any_pick(tx, extensions);
    }

    fn begin_touch_editor(&mut self) {
        self.controls.reset();
        self.editor = Some(touch::EditorState {
            entries: self.controls.entries.clone(),
            selected: None,
            drag: None,
        });
    }

    fn setting_bool(&self, key: &str) -> bool {
        self.panel_data
            .settings
            .as_ref()
            .and_then(|root| root.get(key))
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    }

    fn setting_i64(&self, key: &str) -> i64 {
        self.panel_data
            .settings
            .as_ref()
            .and_then(|root| root.get(key))
            .and_then(|value| value.as_i64())
            .unwrap_or(0)
    }

    fn confirm_modal(&mut self, title: &str, body: &str, action: gameui::PanelAction) {
        if self.panel_data.modal.is_some() { return; }
        use gameui::{Confirmed as C, PanelAction as A};
        let label = match &action {
            A::Confirmed(C::ResetGame { prelaunch: false } | C::ResetRun | C::ResetLayout) => "Reset",
            A::Confirmed(C::ResetGame { prelaunch: true }) => "Restart",
            A::Confirmed(C::Quit) => "Quit",
            A::Confirmed(C::Uninstall(_)) => "Uninstall",
            A::Confirmed(C::ClearAchievements) => "Clear",
            _ => "Confirm",
        };
        self.panel_data.save_import = None;
        self.panel_data.modal = Some(gameui::Modal {
            title: title.to_string(),
            body: body.to_string(),
            actions: vec![
                ("Cancel".to_string(), gameui::PanelAction::ModalClose),
                (label.to_string(), action),
            ],
        });
    }

    fn refresh_sentry(&mut self) {
        self.panel_data.sentry_available = self.core.sentry_available();
        self.panel_data.sentry_ok = self.panel_data.sentry_available && self.core.sentry_get() == 1;
    }

    fn open_panel(&mut self, mut panel: gameui::Panel) {
        if !matches!(panel, gameui::Panel::Controller { .. }) {
            self.panel_data.controller_capture = None;
            self.panel_data.controller_capture_armed = false;
        }
        if !matches!(panel, gameui::Panel::Mods { online: true, .. }) {
            self.close_catalog();
        }
        if matches!(&panel, gameui::Panel::Saves { .. }) {
            if !matches!(self.panel_data.panel, Some(gameui::Panel::Saves { .. })) {
                self.panel_data.saves = None;
            }
            self.panel_data.save_import = None;
            self.panel_data.saves_error = None;
        }
        if !self.prelaunch && matches!(panel, gameui::Panel::Settings { tab: 0 }) {
            panel = gameui::Panel::Settings { tab: 1 };
        }
        if let Some(current) = self.panel_data.panel.take()
            && std::mem::discriminant(&current) != std::mem::discriminant(&panel)
        {
            self.panel_stack.push(current);
        }
        match &panel {
            gameui::Panel::Mods { online: true, .. } => {
                if self.panel_data.catalog.state.is_empty() {
                    self.fetch_catalog();
                }
            }
            gameui::Panel::Console => {
                self.panel_data.console_lines = self
                    .core
                    .console_history()
                    .iter()
                    .map(|line| format!("> {line}"))
                    .collect();
            }
            gameui::Panel::Logs { filter } => {
                if !filter.is_empty() {
                    self.panel_data.log_filter.borrow_mut().apply_controlled_value(filter);
                }
            }
            _ => {}
        }
        self.panel_data.panel = Some(panel);
    }

    fn poll_panels(&mut self, sched: &Scheduler) {
        if !self.core_initialized && !matches!(self.panel_data.panel, Some(gameui::Panel::Controller { .. } | gameui::Panel::Saves { .. })) {
            return;
        }
        if self.core_initialized && self.panel_data.modal.is_none() && !self.panel_data.closing()
            && sched.held_keys.contains(&PhysicalKey::F11) && !self.prev_keys.contains(&PhysicalKey::F11) {
            if matches!(self.panel_data.panel, Some(gameui::Panel::Console)) {
                self.close_panel();
            } else {
                self.open_panel(gameui::Panel::Console);
            }
        }
        if self.core_initialized && self.frame_no % 60 == 0 {
            self.refresh_sentry();
        }
        let panel = self.panel_data.panel.clone();
        match panel {
            Some(gameui::Panel::Settings { .. } | gameui::Panel::Tuner(_)) => {}
            Some(gameui::Panel::Mods { .. }) => {}
            Some(gameui::Panel::Saves { save_name, backups_open }) => {
                if self.panel_data.saves.is_none() && self.panel_data.saves_error.is_none() {
                    match saves::snapshot(&self.launcher) {
                        Ok(library) => {
                            if !library.entries.iter().any(|entry| entry.name == save_name)
                                && let Some(first) = library.entries.first()
                            {
                                self.panel_data.panel = Some(gameui::Panel::Saves {
                                    save_name: first.name.clone(),
                                    backups_open,
                                });
                            }
                            self.panel_data.saves = Some(library);
                        }
                        Err(err) => self.panel_data.saves_error = Some(format!("{err:#}")),
                    }
                }
            }
            Some(gameui::Panel::Logs { .. }) => {
                if let Some(value) = self.core.logs_tail(300)
                    && let Some(items) = value.as_array()
                {
                    self.panel_data.logs = items.clone();
                }
            }
            Some(gameui::Panel::Warp { .. }) => {
                if let Some(value) = self.core.warp_stages() {
                    self.panel_data.warp = Some(value);
                }
            }
            Some(gameui::Panel::Controller { .. }) => {}
            Some(gameui::Panel::Achievements) => {
                if let Some(value) = self.core.achievements_snapshot() {
                    self.panel_data.achievements = Some(value);
                }
            }
            Some(gameui::Panel::EditorDev { .. }) => {
                if let Some(value) = self.core.editor_snapshot() {
                    self.panel_data.editor = Some(value);
                }
            }
            Some(gameui::Panel::Console) => self.panel_data.console_lines.extend(self.core.console_lines()),
            None => {}
        }
    }

    fn editor_group_count(&self, group: &str) -> i32 {
        match group {
            "swords" => self
                .panel_data
                .editor
                .as_ref()
                .and_then(|snap| snap.get("swords"))
                .and_then(|v| v.as_array())
                .map(|items| items.len() as i32)
                .unwrap_or(0),
            "shields" => self
                .panel_data
                .editor
                .as_ref()
                .and_then(|snap| snap.get("shields"))
                .and_then(|v| v.as_array())
                .map(|items| items.len() as i32)
                .unwrap_or(0),
            "clothing" => 4,
            "fused" => 3,
            "mirrors" => 3,
            "skills" => 7,
            "letters" => 16,
            _ => 0,
        }
    }

    fn process_panel_action(&mut self) {
        let action = self.panel_data.pending.borrow_mut().take();
        if let Some(action) = action && !self.panel_data.closing() {
            self.dispatch(action);
        }
    }

    fn dispatch(&mut self, action: gameui::PanelAction) {
        use gameui::{Confirmed as C, PanelAction as A};
        match action {
            A::ClosePanel => self.close_panel(),
            A::OpenPanel(panel) => self.open_panel(panel),
            A::SetSetting(key, value) => self.apply_setting(&key, value),
            A::SetOptions(changes) => { self.apply_changes(changes); }
            A::ChooseOption => self.panel_data.choose_option(),
            A::EditNumber(key, current, min, max, percent) => {
                let text = current.to_string();
                let mut field = self.panel_data.number_text.borrow_mut();
                field.apply_controlled_value(&text);
                field.selection = 0..text.len();
                self.panel_data.number = Some((key, min, max, percent));
                self.panel_data.modal = Some(gameui::Modal {
                    title: gameui::setting_name(key).into(),
                    body: format!("{min} – {max}"),
                    actions: vec![("OK".into(), A::SaveNumber), ("Cancel".into(), A::ModalClose)],
                });
            }
            A::SaveNumber => {
                if let Some((key, min, max, percent)) = self.panel_data.number {
                    let parsed = self.panel_data.number_text.borrow().text.trim().parse::<i64>();
                    let Ok(value) = parsed else {
                        if let Some(modal) = self.panel_data.modal.as_mut() {
                            modal.body = format!("Enter a whole number between {min} and {max}.");
                        }
                        return;
                    };
                    let value = value.clamp(min, max);
                    self.panel_data.number = None;
                    self.panel_data.modal = None;
                    self.apply_setting(key, if percent { serde_json::json!(value as f64 / 100.) } else { value.into() });
                }
            }
            A::OpenDataFolder => {
                if let Err(error) = storage::open() { self.notice("Data Folder", error.to_string()); }
            }
            A::PickDataFolder => self.start_file_pick(FilePickKind::DataFolder),
            A::ResetDataFolder => {
                if let Err(error) = storage::configure(&mut self.panel_data, None) {
                    self.notice("Data Folder Not Changed", error.to_string());
                } else {
                    self.refresh_preferences();
                }
            }
            A::ToggleSentry => {
                self.core.sentry_set(self.core.sentry_get() != 1);
                self.refresh_sentry();
            }
            A::CatalogSort(sort) => {
                self.panel_data.catalog.sort = sort;
                self.dispatch(A::CatalogPage(1));
            }
            A::CatalogCategory(category) => {
                self.panel_data.catalog.category = category;
                self.dispatch(A::CatalogPage(1));
            }
            A::CatalogPage(page) => {
                self.panel_data.catalog.page_num = page;
                self.fetch_catalog();
            }
            A::EditorPicker(key) => {
                if let Some(gameui::Panel::EditorDev { picking, .. }) = &mut self.panel_data.panel {
                    if let Some(name) = key.strip_prefix("text:") {
                        let current = self.panel_data.editor.as_ref()
                            .and_then(|snap| snap[name].as_str()).unwrap_or_default();
                        self.panel_data.editor_text.borrow_mut().apply_controlled_value(current);
                        self.panel_data.editor_text_key = name.to_owned();
                    }
                    *picking = Some(key);
                }
            }
            A::EditorGroup(group, owned) => {
                for index in 0..self.editor_group_count(&group) {
                    let index = if group == "mirrors" { index + 1 } else { index };
                    self.core.editor_toggle_group(group.clone(), index, owned);
                }
            }
            A::SaveEditorText => {
                let text = self.panel_data.editor_text.borrow().text.clone();
                self.dispatch(A::EditorSetString(self.panel_data.editor_text_key.clone(), text));
            }
            A::RunCommand => {
                let text = self.panel_data.console_input.borrow().text.clone();
                self.dispatch(A::ConsoleExec(text));
            }
            A::EndEditing => self.end_editing(),
            A::DiscPick => {
                self.panel_data.modal = None;
                self.start_disc_pick();
            }
            A::EditTouchLayout => self.begin_touch_editor(),
            A::ToggleFullscreen => {
                let current = self.setting_bool("video.enableFullscreen");
                self.apply_setting("video.enableFullscreen", serde_json::json!(!current));
            }
            A::RestoreWindowSize => {
                self.apply_setting("video.enableFullscreen", serde_json::json!(false));
                if self.core_initialized {
                    self.core.restore_window_size();
                }
            }
            A::RestartToMenu => self.confirm_modal("Restart to Menu",
                "Restart Dusklight to the main menu? Unsaved progress will be lost.",
                A::Confirmed(C::ResetGame { prelaunch: true })),
            A::ResetGame => self.confirm_modal("Reset Game",
                "Unsaved progress will be lost.\nTip: You can also reset by holding Start+X+B",
                A::Confirmed(C::ResetGame { prelaunch: false })),
            A::QuitGame => self.confirm_modal("Quit Dusklight",
                if self.prelaunch { "Quit Dusklight?" } else { "Unsaved progress will be lost." },
                A::Confirmed(C::Quit)),
            A::ResetRun => self.confirm_modal("Reset Run", "Reset speedrun data and restart the run?",
                A::Confirmed(C::ResetRun)),
            A::Confirmed(command) => {
                if !self.panel_data.modal.as_ref().is_some_and(|modal| modal.actions.iter()
                    .any(|(_, action)| matches!(action, A::Confirmed(active) if *active == command))) {
                    return;
                }
                self.panel_data.modal = None;
                match command {
                    C::ResetGame { .. } | C::ResetRun => {
                        if let C::ResetGame { prelaunch } = command {
                            self.core.reset_game(prelaunch || self.launcher.modes().len() > 1);
                        } else {
                            self.core.reset_run();
                        }
                        self.panel_data.panel = None;
                        self.panel_data.menu_open = false;
                        self.panel_stack.clear();
                    }
                    C::Quit => {
                        self.stop_game();
                        repame_shell::Quit::default().request();
                    }
                    C::Uninstall(id) => self.modify_mod(mods::Command::Remove(id)),
                    C::ClearAchievements => self.core.achievements_clear(),
                    C::ResetLayout => if let Some(editor) = self.editor.as_mut() {
                        editor.entries = touch::layout(&serde_json::Value::Null);
                        editor.selected = None;
                        editor.drag = None;
                    },
                }
            }
            A::ModToggle(id, on) => self.modify_mod(mods::Command::Enable(id, on)),
            A::ModUninstall(id) => self.confirm_modal("Uninstall Mod", &format!("Uninstall {id}?"), A::Confirmed(C::Uninstall(id))),
            A::ModReload(id) => self.modify_mod(mods::Command::Reload(id)),
            A::ModInstallFile => self.start_file_pick(FilePickKind::ModInstall),
            A::QueueAction(id, action) => self.panel_data.mod_queue.act(&id, action),
            A::CatalogFetch => {
                self.panel_data.catalog.page_num = 1;
                self.fetch_catalog();
            }
            A::CatalogDetail(id) => self.fetch_mod_detail(id),
            A::CatalogInstall => self.queue_catalog_mod(),
            A::Save(action) => self.save_action(action),
            A::LogsClear => {
                self.core.logs_clear();
                self.panel_data.logs.clear();
            }
            A::ConsoleExec(text) => {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    self.panel_data.console_lines.push(format!("> {text}"));
                    self.core.console_exec(text);
                    self.panel_data.console_input.borrow_mut().apply_controlled_value("");
                }
            }
            A::WarpGo => {
                if let Some(gameui::Panel::Warp {
                    region,
                    map,
                    room,
                    point,
                    layer,
                    ..
                }) = self.panel_data.panel
                {
                    let resolved = self
                        .panel_data
                        .warp
                        .as_ref()
                        .and_then(|root| root.as_array())
                        .and_then(|regions| regions.get(region))
                        .and_then(|entry| entry.get("maps"))
                        .and_then(|maps| maps.as_array())
                        .and_then(|maps| maps.get(map))
                        .map(|entry| {
                            let file = entry
                                .get("file")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let room_entry = entry
                                .get("rooms")
                                .and_then(|v| v.as_array())
                                .and_then(|rooms| rooms.get(room));
                            let room_no = room_entry
                                .and_then(|v| v.get("roomNo"))
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                            let point_value = room_entry
                                .and_then(|v| v.get("points"))
                                .and_then(|v| v.as_array())
                                .and_then(|points| points.get(point))
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                            (file, point_value, room_no)
                        });
                    if let Some((file, point_value, room_no)) = resolved {
                        self.core.warp_go(file, point_value as i32, room_no as i32, layer);
                    }
                }
                self.panel_data.panel = None;
                self.panel_data.menu_open = false;
            }
            A::BindCaptureStart(action_idx) => {
                if let Some(gameui::Panel::Controller { port, .. }) = self.panel_data.panel {
                    self.panel_data.controller_capture = None;
                    self.panel_data.controller_capture_armed = false;
                    self.panel_data.panel = Some(gameui::Panel::Controller {
                        port,
                        capturing: Some(action_idx),
                    });
                }
            }
            A::BindClearPort(port) => {
                self.apply_changes(preferences::clear_port(port));
            }
            A::ControllerAssign(port, choice) => {
                self.input_mapper.test_rumble(port, false);
                if self.input_mapper.assign(port, choice) {
                    self.apply_changes(preferences::clear_port(port));
                    self.panel_data.controller_capture = None;
                    self.panel_data.controller_capture_armed = false;
                    if let Some(gameui::Panel::Controller { capturing, .. }) =
                        self.panel_data.panel.as_mut()
                    {
                        *capturing = None;
                    }
                } else {
                    self.notice("Controller Settings", "Could not save controller settings.");
                }
            }
            A::ControllerPage(page) => {
                self.panel_data.controller_page = page.min(4);
                self.panel_data.controller_capture = None;
                self.panel_data.controller_capture_armed = false;
            }
            A::ControllerCapture(target) => {
                self.panel_data.controller_capture = Some(target);
                self.panel_data.controller_capture_armed = false;
            }
            A::ControllerAdjust(port, number, delta) => {
                self.adjust_controller(port, number, delta);
            }
            A::ControllerReset(port) => {
                if !self.input_mapper.clear_device_mapping(port) {
                    self.notice("Controller Settings", "Could not save the controller settings.");
                }
            }
            A::ControllerRumble(port, on) => {
                self.input_mapper.test_rumble(port, on);
            }
            A::ControllerDeadzoneToggle(port, on) => {
                let ok = self.input_mapper.update_device_mapping(port, |mapping| {
                    mapping.dead_zones.use_deadzones = on;
                });
                if !ok {
                    self.notice("Controller Settings", "Could not save the controller settings.");
                }
            }
            A::ControllerForceRumble(port, on) => {
                let ok = self.input_mapper.update_device_mapping(port, |mapping| {
                    mapping.force_device_rumble = on;
                });
                if !ok {
                    self.notice("Controller Settings", "Could not save the controller settings.");
                }
            }
            A::ControllerCancelCapture => {
                self.panel_data.controller_capture = None;
                self.panel_data.controller_capture_armed = false;
            }
            A::AchievementClear(key) => self.core.achievement_clear(&key),
            A::AchievementsClearAll => self.confirm_modal("Clear Achievements", "Clear all achievements?",
                A::Confirmed(C::ClearAchievements)),
            A::EditorSetNumber(key, value) => {
                self.core.editor_set_number(key, value);
            }
            A::EditorSetString(key, value) => {
                self.core.editor_set_string(key, value);
                if let Some(gameui::Panel::EditorDev { tab, picking }) = self.panel_data.panel.clone() {
                    if picking.as_deref().is_some_and(|pick| pick.starts_with("text:")) {
                        self.panel_data.panel = Some(gameui::Panel::EditorDev {
                            tab,
                            picking: None,
                        });
                    }
                }
            }
            A::EditorSetBool(key, value) => {
                self.core.editor_set_bool(key, value);
            }
            A::EditorToggleGroup(group, index, on) => {
                self.core.editor_toggle_group(group, index, on);
            }
            A::EditorItemBit(item_id, on) => {
                self.core.editor_item_bit(item_id, on);
            }
            A::EditorItemsAll(owned) => self.core.editor_items_all(owned),
            A::EditorBugToggle(species, field, on) => {
                self.core.editor_bug_toggle(species, field, on);
            }
            A::MenuBarToggle => self.act(ui::Action::Menu),
            A::Preset(classic) => {
                self.panel_data.modal = None;
                if self.apply_changes(preferences::preset(classic)) {
                    self.play();
                }
            }
            A::ConfirmMismatch => {
                self.panel_data.modal = None;
                if let Some(image) = self.launcher.pending.take() {
                    self.accept_image(image, false);
                }
            }
            A::ModalClose => {
                if self.panel_data.modal.as_ref().is_some_and(gameui::Modal::is_preset) { return; }
                self.panel_data.number = None;
                self.panel_data.modal = None;
                self.panel_data.save_import = None;
                if self.launcher.pending.is_some() {
                    self.cancel_verification();
                }
            }
        }
    }

    fn act(&mut self, action: ui::Action) {
        match action {
            ui::Action::SelectDiscOrPlay => self.play(),
            ui::Action::CycleModePrev => self.cycle_mode(-1),
            ui::Action::CycleModeNext => self.cycle_mode(1),
            ui::Action::SelectDisc => {
                ui::log_control("select disc");
                self.start_disc_pick();
            }
            ui::Action::EditTouchLayout => {
                ui::log_control("edit touch layout");
                self.begin_touch_editor();
            }
            ui::Action::EditorSave => {
                ui::log_control("editor save");
                if let Some(editor) = self.editor.as_ref() {
                    let layout = touch::save_layout(&editor.entries);
                    if self.apply_changes([("game.touchControlsLayout".into(), layout)].into_iter().collect()) {
                        self.editor = None;
                    }
                }
            }
            ui::Action::EditorCancel => {
                ui::log_control("editor cancel");
                self.editor = None;
            }
            ui::Action::EditorReset => {
                self.confirm_modal("Reset Touch Layout?",
                    "Reset controls to their default layout. This will not be saved until you press Save.",
                    gameui::PanelAction::Confirmed(gameui::Confirmed::ResetLayout));
            }
            ui::Action::Settings => {
                ui::log_control("confirm 1");
                let tab = match self.panel_data.panel {
                    Some(gameui::Panel::Settings { tab }) => tab,
                    _ => 0,
                };
                self.open_panel(gameui::Panel::Settings { tab });
            }
            ui::Action::Mods => {
                ui::log_control("confirm 2");
                self.open_panel(gameui::Panel::Mods {
                    online: false,
                    selected: None,
                });
            }
            ui::Action::Quit => {
                ui::log_control("confirm 3");
                self.dispatch(gameui::PanelAction::QuitGame);
            }
            ui::Action::Close => {
                if self.panel_data.modal.is_some() {
                    self.panel_data.act(gameui::PanelAction::ModalClose);
                } else if self.editor.is_some() {
                    self.act(ui::Action::EditorCancel);
                } else if self.launcher.verification.is_some() {
                    self.cancel_verification();
                } else if self.panel_data.panel.is_some() {
                    if !self.panel_data.exit_options() { self.close_panel(); }
                } else if self.panel_data.menu_open {
                    self.panel_data.start_close();
                } else if self.prelaunch {
                    self.act(ui::Action::Quit);
                }
            }
            ui::Action::Menu => {
                if !self.prelaunch && self.core_initialized {
                    self.close_catalog();
                    if self.panel_data.menu_open {
                        self.panel_data.start_close();
                        if self.panel_data.panel.is_some() {
                            self.panel_data.menu_open = false;
                            self.panel_stack.clear();
                        }
                    } else {
                        self.panel_data.menu_open = true;
                        self.panel_data.panel = None;
                        self.panel_stack.clear();
                    }
                }
            }
        }
    }

    fn nav(&mut self, action: nav::NavAction) {
        use nav::NavAction::*;
        if action == Back {
            self.act(ui::Action::Close);
        } else if self.panel_data.modal.is_some() {
            self.panel_data.navigate(action);
        } else if self.editor.is_some() {
            if action == Confirm {
                self.act(ui::Action::EditorSave);
            }
        } else if action == Menu {
            self.act(ui::Action::Menu);
        } else if self.panel_data.panel.is_some() || self.panel_data.menu_open {
            self.panel_data.navigate(action);
        } else if self.prelaunch {
            let focus = self.ui_state.focus.get();
            match action {
                Adjust(step) | Tab(step) if focus == 0 && self.ui_state.can_cycle.get() => self.cycle_mode(step),
                Focus(step) | Adjust(step) | Tab(step) => {
                    let mut next = (focus as isize + step as isize).rem_euclid(4) as usize;
                    if next == 2 && !self.ui_state.mods_ready.get() {
                        next = (next as isize + step as isize).rem_euclid(4) as usize;
                    }
                    self.ui_state.focus.set(next);
                }
                Confirm => self.ui_state.activation.set(Some(ui::LAUNCHER_ACTIONS[focus])),
                _ => {}
            }
        }
    }

    fn end_editing(&self) {
        self.panel_data.text_focused.set(false);
        repose_core::runtime::FocusManager::new(Vec::new(), None).clear_focus(true);
    }

    fn close_panel(&mut self) {
        use gameui::Panel::*;
        self.panel_data.controller_capture = None;
        self.panel_data.controller_capture_armed = false;
        match &mut self.panel_data.panel {
            Some(Controller { capturing, .. }) if capturing.is_some() => *capturing = None,
            Some(EditorDev { picking, .. }) if picking.is_some() => *picking = None,
            Some(Saves { backups_open, .. }) if *backups_open => *backups_open = false,
            Some(Mods { online: true, .. }) if self.panel_data.catalog.detail.is_some() || self.panel_data.catalog.detail_loading => {
                self.close_detail();
            }
            Some(Mods { online: true, .. }) => {
                self.close_catalog();
                self.panel_data.start_close();
            }
            Some(Mods { selected, .. }) if selected.is_some() => *selected = None,
            _ => self.panel_data.start_close(),
        }
    }

    fn view(&mut self, sched: &Scheduler, ctx: &repose_core::RenderContext) -> View {
        #[cfg(all(target_os = "android", feature = "real-core"))]
        {
            let insets = repose_core::locals::window_insets();
            self.core.set_safe_insets(
                insets.left.round() as i32,
                insets.top.round() as i32,
                insets.right.round() as i32,
                insets.bottom.round() as i32,
            );
        }
        repose_core::request_frame();
        let scale = ui::density(sched);
        #[cfg(feature = "recko-shared")]
        if matches!(self.panel_data.panel, Some(gameui::Panel::Settings { .. } | gameui::Panel::Tuner(_))) {
            self.panel_data.render_size = recko_gxapi::cabi::recko_gx_efb_texture()
                .map(|(_, w, h)| (w, h)).unwrap_or_default();
        }
        self.sync_controller_panel(sched);
        self.panel_data.dp_size = (
            sched.size.0 as f32 / scale,
            sched.size.1 as f32 / scale,
        );
        self.panel_data.prelaunch = self.prelaunch;
        self.panel_data.begin_frame();
        let warning = self.panel_data.panel.is_none()
            && self.panel_data.modal.is_none()
            && !self.panel_data.menu_open
            && self.input_mapper.device_for_port(0).is_none()
            && !self.input_mapper.keyboard_active(0)
            && self.injected_pad.is_empty()
            && self.injected_axes.is_empty()
            && self.setting_bool("game.enableControllerToasts")
            && !self.setting_bool("game.enableTouchControls");
        let mut overlays: Vec<View> = vec![];
        if self.panel_data.panel.is_some() && self.editor.is_none() {
            overlays.push(gameui::panel_view(&self.panel_data));
        }
        if let Some(modal) = &self.panel_data.modal {
            overlays.push(gameui::modal_view(modal, &self.panel_data));
        }
        let content = if self.prelaunch {
            let base = if let Some(editor) = self.editor.as_ref() {
                ui::touch_editor(
                    &self.ui_state,
                    editor,
                    ctx,
                    sched.size.0 as f32 / scale,
                    sched.size.1 as f32 / scale,
                )
            } else {
                let assets = self.ui_assets.get_or_insert_with(|| ui::Assets::load(ctx));
                let elapsed = self.intro_started_at.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
                ui::view(ctx, sched, assets, &self.ui_state, elapsed, warning)
            };
            if overlays.is_empty() {
                base
            } else {
                let mut children = vec![base];
                children.extend(overlays);
                ZStack(Modifier::new().fill_max_size()).child(children)
            }
        } else {
            let mut children = vec![Callback::embedded_view(
                Modifier::new().fill_max_size(),
                self.runtime.viewport(),
            )];
            if let Some(editor) = self.editor.as_ref() {
                children.push(ui::touch_editor(
                    &self.ui_state,
                    editor,
                    ctx,
                    sched.size.0 as f32 / scale,
                    sched.size.1 as f32 / scale,
                ));
            } else {
                children.push(ui::touch_overlay(
                    &self.ui_state,
                    ctx,
                    sched.size.0 as f32 / scale,
                    sched.size.1 as f32 / scale,
                ));
                if self.panel_data.panel.is_none() && self.panel_data.modal.is_none() {
                    let active_mods: Vec<String> = self.panel_data.mods.as_ref()
                        .and_then(|value| value["mods"].as_array())
                        .map(|mods| mods.iter().filter(|entry| entry["active"] == true)
                            .map(|entry| entry["name"].as_str().filter(|s| !s.is_empty())
                                .or_else(|| entry["id"].as_str()).unwrap_or_default().to_owned())
                            .collect())
                        .unwrap_or_default();
                    let show_input = self.setting_bool("game.showInputViewer");
                    let hud = overlay::Hud {
                        corner: self.setting_bool("game.enableFpsOverlay").then(|| self.setting_i64("game.fpsOverlayCorner")),
                        speedrun: self.panel_data.speedrun,
                        show_rta: self.setting_bool("game.showSpeedrunRTATimer"),
                        active_mods: &active_mods,
                        input: show_input.then(|| (&self.input, self.runtime.motion().map(|m| m.angular_velocity))),
                        show_gyro: self.setting_bool("game.showInputViewerGyro"),
                        controller_warning: warning,
                    };
                    children.extend(self.overlay.views(
                        self.panel_data.dp_size.0,
                        self.panel_data.dp_size.1,
                        &hud,
                    ));
                }
                if self.panel_data.menu_open
                    && self.panel_data.panel.is_none()
                    && self.panel_data.modal.is_none()
                {
                    let current_mode = self.ui_state.current_mode.borrow().clone();
                    let achievements_visible = current_mode.is_empty()
                        || current_mode == "vanilla"
                        || current_mode == "vanilla_speedrun";
                    children.push(
                        Box(Modifier::new()
                            .fill_max_size()
                            .content_alignment(Alignment::TopStart))
                        .child(gameui::menu_bar_view(
                            &self.panel_data,
                            self.setting_bool("backend.enableAdvancedSettings"),
                            self.panel_data.speedrun,
                            achievements_visible,
                        )),
                    );
                }
            }
            children.extend(overlays);
            ZStack(Modifier::new().fill_max_size()).child(children)
        };
        let tracker = self.touch_menu.clone();
        let pending = self.touch_menu_pending.clone();
        let touches = self.touches.clone();
        let panel_state = self.ui_state.panel.clone();
        let prelaunch = self.prelaunch && self.editor.is_none();
        let touch = move |event: PointerEvent| {
            if event.kind != PointerKind::Touch {
                return;
            }
            if !prelaunch {
                touches.borrow_mut().push(TouchEvent {
                    id: event.id.0,
                    kind: event.event,
                    position: event.window_position,
                });
                repose_core::request_frame();
                return;
            }
            if panel_state.borrow().is_empty()
                && tracker.borrow_mut().event(
                    event.id.0,
                    event.event,
                    event.window_position,
                    scale,
                    Instant::now(),
                )
            {
                pending.set(pending.get() + 1);
                repose_core::request_frame();
            }
        };
        ZStack(Modifier::new()
            .fill_max_size()
            .on_pointer_down(touch.clone())
            .on_pointer_move(touch.clone())
            .on_pointer_up(touch.clone())
            .on_pointer_cancel(touch))
        .child(vec![content])
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop_game();
    }
}

fn env_u32(name: &str, fallback: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}

fn remembered_size() -> (u32, u32) {
    let fallback = (env_u32("DUSK_WINDOW_WIDTH", 1280), env_u32("DUSK_WINDOW_HEIGHT", 720));
    let settings = window_settings::WindowSettings::from_env();
    if window_settings::WindowSettings::enabled() {
        settings.load().unwrap_or(fallback)
    } else {
        fallback
    }
}

fn root_factory()
    -> impl FnMut(&mut Scheduler, &repose_core::RenderContext) -> View + 'static
{
    ui::install_fonts();
    let settings = window_settings::WindowSettings::from_env();
    let remember = window_settings::WindowSettings::enabled();
    let last_size = Rc::new(Cell::new(remembered_size()));
    let size_saver = settings.clone();

    let mut host: Option<Host> = None;
    move |sched: &mut Scheduler, ctx: &repose_core::RenderContext| {
        if remember && sched.size != last_size.get() {
            last_size.set(sched.size);
            size_saver.save(sched.size.0, sched.size.1);
        }
        let host = host.get_or_insert_with(|| {
            let size = if cfg!(feature = "real-core") { sched.size } else { (640, 360) };
            let host = Host::new(env_u32("DUSK_FRAME_WIDTH", size.0), env_u32("DUSK_FRAME_HEIGHT", size.1));
            let request = host.back_request.clone();
            let available = host.back_available.clone();
            let handler_request = request.clone();
            let handler = Rc::new(move || {
                handler_request.set(true);
                repose_core::request_frame();
                true
            });
            let check = Rc::new(move || available.get());
            repose_navigation::back::set_checked(Some(handler), Some(check));
            host
        });
        // The core is created with the window size of the first frame, which on
        // Android can be the pre-rotation size, so keep it in step after that.
        if cfg!(feature = "real-core") && sched.size != (host.width(), host.height()) {
            host.resize(sched.size.0, sched.size.1);
        }
        host.advance(sched);
        host.view(sched, ctx)
    }
}

fn retained_root() -> impl FnMut(&mut Scheduler, &repose_core::RenderContext) -> View + 'static {
    let mut retained = repame_shell::RetainedRoot::new();
    let mut root = root_factory();
    move |sched, ctx| retained.call(sched, |sched| root(sched, ctx))
}

fn runner_options() -> repose_platform::ReposeOptions {
    use repose_core::PresentModePref;
    let prefs = preferences::effective(&preferences::snapshot());
    let present_mode = if prefs["video.enableVsync"] == true {
        PresentModePref::Fifo
    } else {
        PresentModePref::Immediate
    };
    repose_platform::ReposeOptions { present_mode, ..Default::default() }
}

#[cfg(not(target_os = "android"))]
pub fn run() -> anyhow::Result<()> {
    set_graphics_backend();
    audio::watch_lifecycle();
    let config = repose_platform::AppConfig {
        common: runner_options(),
        window_title: "Dusklight".into(),
        window_size: remembered_size(),
        fullscreen: preferences::snapshot()["video.enableFullscreen"] == true,
        enable_inspector: false,
    };
    repose_platform::run_desktop_app_with_config(retained_root(), config)?;
    Ok(())
}

#[cfg(target_os = "android")]
pub fn run_android(app: winit::platform::android::activity::AndroidApp) -> anyhow::Result<()> {
    rlobkit_dialogs::init();
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    rlobkit_app_events::system_bars::set_edge_to_edge(
        rlobkit_app_events::system_bars::EdgeToEdgeMode::Immersive,
    );
    let _ = rlobkit_app_events::jni::verify_linked();
    set_graphics_backend();
    audio::watch_lifecycle();
    #[cfg(feature = "real-core")]
    winit::platform::android::set_input_event_filter(Some(console_host::android::filter));
    let options = repose_platform::AndroidOptions { common: runner_options(), ..Default::default() };
    repose_platform::android::run_android_app_with_options(app, retained_root(), options)
}

fn set_graphics_backend() {
    if std::env::var_os("REPOSE_WGPU_BACKENDS").is_none()
        && let Some(id) = preferences::snapshot()["backend.graphicsBackend"].as_str()
        && id != "auto" && preferences::backends().any(|(name, _)| name == id)
    {
        set_env("REPOSE_WGPU_BACKENDS", id);
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeGamepad(
    mut env: jni::EnvUnowned,
    _class: jni::sys::jclass,
    id: i32,
    name: jni::sys::jstring,
    descriptor: jni::sys::jstring,
    vendor: i32,
    product: i32,
    axes: i32,
) {
    if name.is_null() {
        console_host::android::disconnect(id);
        return;
    }
    env.with_env(|env| -> jni::errors::Result<()> {
        let name = unsafe { jni::objects::JString::from_raw(env, name) }.try_to_string(env)?;
        let serial = unsafe { jni::objects::JString::from_raw(env, descriptor) }.try_to_string(env)?;
        console_host::android::connect(id, name, serial, vendor as u16, product as u16, axes);
        Ok(())
    }).resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = run_android(app) {
        eprintln!("Dusklight host failed: {error:?}");
    }
}
