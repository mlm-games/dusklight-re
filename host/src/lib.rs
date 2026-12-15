use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use repose_core::input::{
    GamepadAxis, GamepadButton, PhysicalKey, PointerButton, PointerEvent, PointerEventKind,
    PointerKind,
};
use repose_core::runtime::Scheduler;
use repose_core::{Alignment, Modifier, View};
use repame_shell::MotionSource;
use repose_render_wgpu::Callback;
use repose_ui::{Box, ViewExt, ZStack};
use web_time::Instant;

mod abi;
mod assets;
mod audio;
mod core;
mod disc;
mod gameui;
mod input;
mod touch;
mod nav;
mod settings;
mod touch_menu;
mod ui;
mod viewport;
mod window_settings;

use core::{Core, default_core};
use viewport::{Frame, GameViewport};

fn set_env(key: &str, value: &str) {
    // Callers run on the host main thread; other threads only read env at startup.
    unsafe { std::env::set_var(key, value) };
}

const TICK: Duration = Duration::from_nanos(1_000_000_000 / 30);
const MAX_CATCHUP: Duration = Duration::from_millis(250);

enum FilePickKind {
    ModInstall,
    SaveImport(String),
}

fn sdl_button(button: GamepadButton) -> i32 {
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



struct Host {
    core: Box<dyn Core>,
    pointer: Option<(f32, f32)>,
    frame: Arc<Mutex<Frame>>,
    paused: Rc<Cell<bool>>,
    last: Instant,
    fps_clock: Instant,
    fps_frames: u32,
    fps: f32,
    intro_started_at: Option<Instant>,
    rate_clock: Instant,
    rate_frames: u32,
    rate_ticks_prev: u64,
    accumulator: Duration,
    frame_no: u64,
    ticks: u64,
    input: abi::HostInput,
    focused_prev: bool,
    prelaunch: bool,
    core_initialized: bool,
    pending_size: (u32, u32),
    ui_assets: Option<ui::Assets>,
    ui_state: ui::State,
    prev_keys: HashSet<PhysicalKey>,
    prev_pad: HashSet<GamepadButton>,
    prev_stick_direction: i8,
    key_repeat: std::collections::HashMap<i8, (Instant, Instant)>,
    pad_repeat: std::collections::HashMap<i8, (Instant, Instant)>,
    touch_menu: Rc<RefCell<touch_menu::TouchMenuTap>>,
    touch_fifo: Option<std::fs::File>,
    injected_pad: HashSet<GamepadButton>,
    injected_axes: std::collections::HashMap<GamepadAxis, f32>,
    pending_axis: i8,
    touch_menu_pending: Rc<Cell<usize>>,
    staging: Rc<RefCell<repame_shell::Staging>>,
    motion: repame_shell::MotionPoller,
    touch_positions: std::collections::HashMap<u64, (f32, f32)>,
    stage_ratio: (f32, f32),
    touch_buffer: Vec<u8>,
    disc_pick_rx: Option<std::sync::mpsc::Receiver<Result<disc::DiscMsg, String>>>,
    file_pick_rx: Option<(std::sync::mpsc::Receiver<Option<std::path::PathBuf>>, FilePickKind)>,
    save_export_rx: Option<std::sync::mpsc::Receiver<bool>>,
    panel_data: gameui::PanelData,
    pending_settings: Vec<(String, serde_json::Value)>,
    display_scale: f32,
    prelaunch_modal_key: String,
    editor: Option<touch::EditorState>,
    screen_size: Arc<std::sync::atomic::AtomicU64>,
    applied_scale: u32,
    last_aspect_sent: i32,
    saved_settings: settings::HostSettings,
}

impl Host {
    fn new(width: u32, height: u32) -> Self {
        let mut core = default_core();
        #[cfg(feature = "recko-shared")]
        {
            recko_gxapi::recko_gx_require_external_device();
        }
        #[cfg(not(feature = "recko-shared"))]
        core.init(width, height);
        if std::env::var_os("DUSK_DISC_PATH").is_some() && std::env::var_os("DUSK_DISC_STATUS").is_none() {
            set_env("DUSK_DISC_STATUS", "good");
        }
        if std::env::var_os("DUSK_DISC_PATH").is_none()
            && let Some(path) = disc::remembered()
        {
            set_env("DUSK_DISC_PATH", &path.to_string_lossy());
            set_env("DUSK_DISC_STATUS", "good");
            if let Some(name) = path.file_name() {
                set_env("DUSK_DISC_DETAIL", &name.to_string_lossy());
            }
        }
        let loaded_settings = settings::load();
        let now = Instant::now();
        let mut host = Self {
            core: Box::new(core),
            frame: Arc::new(Mutex::new(Frame::default())),
            paused: Rc::new(Cell::new(false)),
            pointer: None,
            last: now,
            fps_clock: now,
            fps_frames: 0,
            fps: 0.0,
            intro_started_at: None,
            rate_clock: now,
            rate_frames: 0,
            rate_ticks_prev: 0,
            accumulator: Duration::ZERO,
            frame_no: 0,
            ticks: 0,
            input: abi::HostInput::default(),
            focused_prev: true,
            core_initialized: cfg!(not(feature = "recko-shared")),
            pending_size: (width, height),
            prelaunch: std::env::var("DUSK_SCREEN")
                .map(|value| value != "game")
                .unwrap_or(true),
            ui_assets: None,
            ui_state: ui::State::default(),
            prev_keys: HashSet::new(),
            prev_pad: HashSet::new(),
            prev_stick_direction: 0,
            key_repeat: std::collections::HashMap::new(),
            pad_repeat: std::collections::HashMap::new(),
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
            staging: repame_shell::Staging::shared(),
            motion: repame_shell::MotionPoller::new(),
            touch_positions: std::collections::HashMap::new(),
            stage_ratio: (1.0, 1.0),
            touch_buffer: Vec::new(),
            disc_pick_rx: None,
            file_pick_rx: None,
            save_export_rx: None,
            panel_data: gameui::PanelData::default(),
            pending_settings: Vec::new(),
            display_scale: 0.0,
            prelaunch_modal_key: String::new(),
            editor: None,
            screen_size: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            applied_scale: 0,
            last_aspect_sent: -99,
            saved_settings: loaded_settings,
        };
        host.ui_state.render_scale.set(loaded_settings.scale_mode);
        host.ui_state.aspect.set(loaded_settings.aspect);
        if std::env::var("DUSK_DISC_STATUS").ok().as_deref() == Some("good") {
            host.ui_state.disc_status.set(1);
            host.ui_state.disc_detail.replace(
                std::env::var("DUSK_DISC_DETAIL").unwrap_or_default(),
            );
        }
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

    fn advance(&mut self, sched: &mut Scheduler) {
        if (sched.scale - self.display_scale).abs() > 0.001 {
            self.display_scale = sched.scale;
            set_env("DUSK_HOST_DISPLAY_SCALE", &sched.scale.to_string());
        }
        if self.core_initialized && self.core.finished() {
            self.core.shutdown();
            repame_shell::Quit::default().request();
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last).min(MAX_CATCHUP);
        self.last = now;
        #[cfg(feature = "recko-shared")]
        if !self.core_initialized
            && !self.prelaunch
            && recko_gxapi::recko_gx_has_external_device()
        {
            self.core.init(self.pending_size.0, self.pending_size.1);
            self.core_initialized = true;
        }
        self.stage_ratio = (
            sched.scale.max(1e-6) / sched.size.0.max(1) as f32,
            sched.scale.max(1e-6) / sched.size.1.max(1) as f32,
        );
        self.read_touch_fifo(sched);
        self.drain_staged_touches(
            sched.size.0 as f32 / sched.scale,
            sched.size.1 as f32 / sched.scale,
            sched.scale,
        );
        if !self.prelaunch
            && self.editor.is_none()
            && self.panel_data.panel.is_none()
            && self.panel_data.modal.is_none()
        {
            let points = sched.touch_points.clone();
            if self
                .touch_menu
                .borrow_mut()
                .sync_points(&points, sched.scale, Instant::now())
            {
                self.act(ui::Action::Menu);
            }
        }
        self.poll_disc_pick();
        self.poll_file_picks();
        self.process_panel_action();
        self.poll_panels(sched);
        self.poll_prelaunch_info();
        {
            let open = self.panel_data.panel.is_some() || self.panel_data.modal.is_some();
            let mut panel = self.ui_state.panel.borrow_mut();
            let wanted = if open { "panel" } else { "" };
            if panel.as_str() != wanted {
                *panel = wanted.to_string();
            }
        }
        self.apply_settings();
        if self.core_initialized && self.editor.is_none()
            && let Some(snap) = self.core.touch_snapshot()
        {
            self.ui_state.touch_snap.set(snap);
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
        self.ui_state.focused.set(sched.window_focused);
        let force_focus = std::env::var_os("DUSK_IGNORE_FOCUS").is_some();
        self.input = input::sample(sched, &mut self.pointer, force_focus);
        input::apply_injected_pad(&mut self.input, &self.injected_pad);
        self.update_nav(sched);
        self.motion.poll();
        if self.core_initialized
            && let Some(motion) = self.motion.source(repose_core::input::GamepadId(0)).sample()
        {
            self.core.gyro(motion.angular_velocity);
            self.core.accel(motion.acceleration);
        }

        if !self.core_initialized {
            // Shared-device mode: core starts on first in-game frame,
            // after the viewport callback hands recko our device.
        } else if !sched.window_focused && !force_focus {
            if self.focused_prev {
                self.core
                    .tick(&abi::HostInput::default(), TICK.as_secs_f64());
            }
            self.accumulator = Duration::ZERO;
        } else {
            self.accumulator += dt;
            while self.accumulator >= TICK {
                if !self.paused.get() {
                    self.core.tick(&self.input, TICK.as_secs_f64());
                    self.ticks += 1;
                }
                self.accumulator -= TICK;
            }
        }
        self.focused_prev = sched.window_focused;

        if self.core_initialized {
            self.core.ensure_audio();
        }

        #[cfg(not(feature = "recko-shared"))]
        if self.core_initialized
            && let Ok(mut frame) = self.frame.lock()
        {
            let (width, height) = self.core.frame(&mut frame.rgba);
            frame.width = width;
            frame.height = height;
        }

        self.frame_no += 1;
        self.fps_frames += 1;
        let since = now.duration_since(self.fps_clock);
        if since >= Duration::from_millis(500) {
            self.fps = self.fps_frames as f32 / since.as_secs_f32();
            self.fps_frames = 0;
            self.fps_clock = now;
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

    /// Convert the shell's staged contacts into core touch phases. `touch_contacts`
    /// consumes the press edges once per frame; `take_touch_released` yields the
    /// lifted ids, which no longer have a staged position, so the last known
    /// normalized position is kept for the release.
    fn drain_staged_touches(&mut self, dp_w: f32, dp_h: f32, scale: f32) {
        let (contacts, released) = {
            let mut staging = self.staging.borrow_mut();
            let contacts = staging.touch_contacts();
            let released = staging.take_touch_released();
            (contacts, released)
        };
        if self.editor.is_some() {
            let simplified: Vec<(u64, bool, f32, f32)> = contacts
                .iter()
                .map(|c| (c.id, c.just_pressed, c.pos.x, c.pos.y))
                .collect();
            self.drain_editor_touches(&simplified, &released, dp_w, dp_h, scale);
            return;
        }
        if self.prelaunch {
            return;
        }
        if self.panel_data.panel.is_some()
            || self.panel_data.menu_open
            || self.panel_data.modal.is_some()
        {
            return;
        }
        for contact in &contacts {
            let x = contact.pos.x * self.stage_ratio.0;
            let y = contact.pos.y * self.stage_ratio.1;
            let phase = if contact.just_pressed { 0 } else { 1 };
            self.touch_positions.insert(contact.id, (x, y));
            self.core.touch(contact.id, phase, x, y);
        }
        for id in released {
            if let Some((x, y)) = self.touch_positions.remove(&id) {
                self.core.touch(id, 2, x, y);
            }
        }
    }

    fn drain_editor_touches(
        &mut self,
        contacts: &[(u64, bool, f32, f32)],
        released: &[u64],
        dp_w: f32,
        dp_h: f32,
        scale: f32,
    ) {
        fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            dx * dx + dy * dy
        }
        for &(contact_id, just_pressed, pos_x, pos_y) in contacts {
            let pointer = [pos_x / scale, pos_y / scale];
            if just_pressed {
                let mut started = false;
                if let Some(editor) = self.editor.as_ref()
                    && let Some(selected) = editor.selected
                {
                    let visual = touch::resolve_layout(
                        &touch::ControlProps::from(&editor.entries[selected]),
                        dp_w,
                        dp_h,
                    );
                    for (handle, center) in touch::handle_centers(visual) {
                        if dist2(pointer, center) <= 16.0 * 16.0 {
                            let props = touch::ControlProps::from(&editor.entries[selected]);
                            self.editor.as_mut().unwrap().drag = Some(touch::EditorDrag {
                                index: selected,
                                touch_id: contact_id,
                                start_pointer: pointer,
                                start_visual: visual,
                                start_props: props,
                                handle,
                                dragging: false,
                            });
                            started = true;
                            break;
                        }
                    }
                }
                if !started {
                    let mut hit: Option<usize> = None;
                    if let Some(editor) = self.editor.as_ref() {
                        for index in (0..editor.entries.len()).rev() {
                            let visual = touch::resolve_layout(
                                &touch::ControlProps::from(&editor.entries[index]),
                                dp_w,
                                dp_h,
                            );
                            if pointer[0] >= visual.l - 4.0
                                && pointer[0] <= visual.l + visual.w + 4.0
                                && pointer[1] >= visual.t - 4.0
                                && pointer[1] <= visual.t + visual.h + 4.0
                            {
                                hit = Some(index);
                                break;
                            }
                        }
                    }
                    if let Some(index) = hit {
                        let editor = self.editor.as_mut().unwrap();
                        editor.selected = Some(index);
                        let props = touch::ControlProps::from(&editor.entries[index]);
                        let visual = touch::resolve_layout(&props, dp_w, dp_h);
                        editor.drag = Some(touch::EditorDrag {
                            index,
                            touch_id: contact_id,
                            start_pointer: pointer,
                            start_visual: visual,
                            start_props: props,
                            handle: touch::EditHandle::Move,
                            dragging: false,
                        });
                    } else if let Some(editor) = self.editor.as_mut() {
                        editor.selected = None;
                    }
                }
            }
            let drag = self.editor.as_ref().and_then(|editor| {
                editor.drag.as_ref().filter(|drag| drag.touch_id == contact_id).map(|drag| {
                    (
                        drag.index,
                        drag.handle,
                        drag.start_visual,
                        drag.start_pointer,
                        drag.start_props,
                        drag.dragging,
                    )
                })
            });
            if let Some((index, handle, start_visual, start_pointer, start_props, was_dragging)) = drag {
                let dragging = was_dragging || dist2(pointer, start_pointer) > 36.0;
                if let Some(editor) = self.editor.as_mut()
                    && let Some(active) = editor.drag.as_mut()
                {
                    active.dragging = dragging;
                }
                if dragging {
                    let id = self.editor.as_ref().unwrap().entries[index].id_str().to_string();
                    let (rect, resize_props) = touch::rect_for_edit(
                        handle,
                        start_visual,
                        &start_props,
                        pointer,
                        start_pointer,
                        &id,
                        dp_w,
                        dp_h,
                    );
                    let rect = touch::clamp_visual_rect(&id, rect, dp_w, dp_h);
                    let props = touch::edited_props(handle, rect, resize_props);
                    let props = touch::encode_props(props, rect, dp_w, dp_h);
                    let mut entry = self.editor.as_ref().unwrap().entries[index];
                    entry.x = props.x;
                    entry.y = props.y;
                    entry.w = props.w;
                    entry.h = props.h;
                    entry.scale = props.scale;
                    entry.anchor = props.anchor;
                    self.core.touch_layout_set(index as u32, &entry);
                    self.editor.as_mut().unwrap().entries[index] = entry;
                }
            }
        }
        for id in released {
            if let Some(editor) = self.editor.as_mut()
                && editor.drag.as_ref().is_some_and(|drag| drag.touch_id == *id)
            {
                editor.drag = None;
            }
        }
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
            if !self.prelaunch {
                let dp = glam::Vec2::new(x * sched.scale, y * sched.scale);
                let mut staging = self.staging.borrow_mut();
                match event {
                    PointerEventKind::Down(_) => staging.touch_down(id, dp),
                    PointerEventKind::Move => staging.touch_move(id, dp),
                    PointerEventKind::Up(_) | PointerEventKind::Cancel => {
                        staging.touch_up(id);
                    }
                    _ => {}
                }
                continue;
            }
            let x = x * sched.size.0 as f32;
            let y = y * sched.size.1 as f32;
            let position = repose_core::Vec2 { x, y };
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
        let pad = sched.gamepads.first();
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
            }
            synthetic_pad = fake;
            Some(&synthetic_pad)
        };
        let mut pad_nav = nav::pad_actions(pad, &self.prev_pad, self.prev_stick_direction);
        if self.pending_axis != 0 {
            pad_nav.actions.push(nav::NavAction::Focus(self.pending_axis));
            self.pending_axis = 0;
        }
        let mut actions = nav::keyboard_actions(held, &self.prev_keys);
        actions.extend(pad_nav.actions);
        for _ in 0..self.touch_menu_pending.replace(0) {
            actions.push(nav::NavAction::Menu);
        }

        let now = Instant::now();
        let mut key_active = std::collections::HashSet::new();
        for step in nav::held_key_focus(held) {
            key_active.insert(step);
            let entry = self.key_repeat.entry(step).or_insert((now, now));
            let held_for = now.duration_since(entry.0).as_secs_f32();
            if held_for >= 0.65 {
                while now.duration_since(entry.1).as_secs_f32() >= 0.043 {
                    actions.push(nav::NavAction::Focus(step));
                    entry.1 += Duration::from_secs_f32(0.043);
                }
            }
        }
        self.key_repeat.retain(|step, _| key_active.contains(step));

        let mut pad_active = std::collections::HashSet::new();
        for step in nav::held_pad_focus(pad) {
            pad_active.insert(step);
            let entry = self.pad_repeat.entry(step).or_insert((now, now));
            let held_for = now.duration_since(entry.0).as_secs_f32();
            if held_for >= 0.32 {
                let interval = 0.12 - 0.075 * held_for.min(1.0);
                while now.duration_since(entry.1).as_secs_f32() >= interval {
                    actions.push(nav::NavAction::Focus(step));
                    entry.1 += Duration::from_secs_f32(interval);
                }
            }
        }
        self.pad_repeat.retain(|step, _| pad_active.contains(step));

        for action in actions {
            self.nav(action);
        }
        self.prev_stick_direction = pad_nav.stick_direction;

        if let Some(action) = self.ui_state.activation.take() {
            self.act(action);
        }

        self.prev_keys = held.clone();
        self.prev_pad = pad.map(|p| p.pressed.clone()).unwrap_or_default();
    }

    fn start_disc_pick(&mut self) {
        if self.disc_pick_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.disc_pick_rx = Some(rx);
        disc::spawn_picker(tx);
    }

    fn poll_disc_pick(&mut self) {
        let Some(rx) = self.disc_pick_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(disc::DiscMsg::Picked(name))) => {
                set_env("DUSK_DISC_STATUS", "verifying");
                set_env("DUSK_DISC_DETAIL", &name);
                self.ui_state.disc_status.set(2);
                self.ui_state.disc_detail.replace(name);
            }
            Ok(Ok(disc::DiscMsg::Ready(path))) => {
                self.disc_pick_rx = None;
                ui::log_control(&format!("disc picked {}", path.display()));
                disc::remember(&path);
                set_env("DUSK_DISC_PATH", &path.to_string_lossy());
                set_env("DUSK_DISC_STATUS", "good");
                if let Some(name) = path.file_name() {
                    set_env("DUSK_DISC_DETAIL", &name.to_string_lossy());
                    self.ui_state.disc_detail.replace(name.to_string_lossy().into_owned());
                }
                self.ui_state.disc_status.set(1);
                self.core.prelaunch_set_disc(&path.to_string_lossy());
            }
            Ok(Err(error)) => {
                self.disc_pick_rx = None;
                ui::log_control(&format!("disc pick ended: {error}"));
                if self.ui_state.disc_status.get() == 2 {
                    self.ui_state
                        .disc_status
                        .set(if disc::remembered().is_some() { 1 } else { 0 });
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.disc_pick_rx = None;
            }
        }
    }

    fn apply_settings(&mut self) {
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
            let screen_h = (self.screen_size.load(std::sync::atomic::Ordering::Relaxed) & 0xffff_ffff) as u32;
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
        if let Some(rx) = self.save_export_rx.as_ref()
            && let Ok(done) = rx.try_recv()
        {
            ui::log_control(&format!("save export saver finished: {done}"));
            self.save_export_rx = None;
        }
        let Some((rx, kind)) = self.file_pick_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Some(path)) => {
                match kind {
                    FilePickKind::ModInstall => {
                        ui::log_control(&format!("mod install {}", path.display()));
                        self.core.mod_install(&path.to_string_lossy());
                    }
                    FilePickKind::SaveImport(name) => {
                        let name = name.clone();
                        ui::log_control(&format!("save import {name} from {}", path.display()));
                        self.core.save_import(&name, &path.to_string_lossy(), 0);
                    }
                }
                self.file_pick_rx = None;
            }
            Ok(None) => {
                self.file_pick_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.file_pick_rx = None;
            }
        }
    }

    fn start_file_pick(&mut self, kind: FilePickKind) {
        if self.file_pick_rx.is_some() {
            return;
        }
        let extensions = match &kind {
            FilePickKind::ModInstall => vec!["zip".to_string(), "duskmod".to_string()],
            FilePickKind::SaveImport(_) => {
                vec!["zip".to_string(), "gci".to_string(), "bin".to_string()]
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.file_pick_rx = Some((rx, kind));
        disc::spawn_any_pick(tx, extensions);
    }

    fn begin_touch_editor(&mut self) {
        self.core.touch_layout_begin();
        self.editor = Some(touch::EditorState {
            entries: self.core.touch_layout_all(),
            selected: None,
            drag: None,
            confirm_reset: false,
        });
    }

    fn apply_setting(&mut self, key: &str, value: serde_json::Value) {
        if self.core_initialized {
            self.core.settings_set(key, &value);
        } else {
            self.pending_settings.retain(|(name, _)| name != key);
            self.pending_settings.push((key.to_string(), value));
        }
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
        self.panel_data.modal = Some(gameui::Modal {
            title: title.to_string(),
            body: body.to_string(),
            actions: vec![
                ("Confirm".to_string(), action),
                ("Cancel".to_string(), gameui::PanelAction::ModalClose),
            ],
        });
    }

    fn refresh_sentry(&mut self) {
        self.panel_data.sentry_ok =
            self.core.sentry_available() && self.core.sentry_get() == 1;
    }

    fn fetch_catalog(&mut self) {
        let search = self.panel_data.search_input.borrow().text.clone();
        self.core.catalog_fetch(
            &search,
            &self.panel_data.catalog.category.clone(),
            self.panel_data.catalog.sort,
            self.panel_data.catalog.page_num.max(1),
        );
        self.panel_data.catalog.state = "loading".to_string();
    }

    fn open_panel(&mut self, panel: gameui::Panel) {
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
                    self.panel_data.log_filter.borrow_mut().text = filter.clone();
                }
            }
            _ => {}
        }
        self.panel_data.panel = Some(panel);
    }

    fn poll_panels(&mut self, sched: &Scheduler) {
        if !self.core_initialized {
            if matches!(
                self.panel_data.panel,
                Some(gameui::Panel::Settings { .. } | gameui::Panel::Tuner)
            ) {
                let path = std::env::var("DUSK_DISC_PATH")
                    .ok()
                    .filter(|value| !value.is_empty())
                    .or_else(|| disc::remembered().map(|path| path.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                let mut object = serde_json::Map::new();
                object.insert(
                    "backend.isoPath".to_string(),
                    serde_json::Value::String(path),
                );
                for (key, value) in &self.pending_settings {
                    object.insert(key.clone(), value.clone());
                }
                self.panel_data.settings = Some(serde_json::Value::Object(object));
            }
            return;
        }
        if !self.pending_settings.is_empty() {
            for (key, value) in std::mem::take(&mut self.pending_settings) {
                self.apply_setting(&key, value);
            }
        }
        if sched.held_keys.contains(&PhysicalKey::F11) && !self.prev_keys.contains(&PhysicalKey::F11) {
            if matches!(self.panel_data.panel, Some(gameui::Panel::Console)) {
                self.panel_data.panel = None;
            } else {
                self.open_panel(gameui::Panel::Console);
            }
        }
        self.panel_data.speedrun = self.core.speedrun_active();
        if self.frame_no % 60 == 0 {
            self.refresh_sentry();
        }
        if !self.prelaunch
            && let Some(value) = self.core.toasts_snapshot()
        {
            if let Some(items) = value.as_array() {
                self.panel_data.toasts = items
                    .iter()
                    .map(|item| gameui::Toast {
                        kind: item.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        title: item.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        content: item
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                    .collect();
            }
        }
        let panel = self.panel_data.panel.clone();
        match panel {
            Some(gameui::Panel::Settings { .. } | gameui::Panel::Tuner) => {
                if let Some(value) = self.core.settings_snapshot() {
                    self.panel_data.settings = Some(value);
                }
            }
            Some(gameui::Panel::Mods { online: true, .. }) => {
                if let Some(value) = self.core.catalog_poll() {
                    match value.get("state").and_then(|v| v.as_str()) {
                        Some("ready") => {
                            self.panel_data.catalog.page_num =
                                value.get("page").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
                            self.panel_data.catalog.page = Some(value);
                            self.panel_data.catalog.state = "ready".to_string();
                            self.panel_data.catalog.error.clear();
                        }
                        Some("error") => {
                            self.panel_data.catalog.state = "error".to_string();
                            self.panel_data.catalog.error = value
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("fetch failed")
                                .to_string();
                        }
                        Some("loading") => {
                            self.panel_data.catalog.state = "loading".to_string();
                        }
                        _ => {}
                    }
                }
                if self.panel_data.catalog.detail_loading
                    && let Some(value) = self.core.catalog_detail_poll()
                {
                    match value.get("state").and_then(|v| v.as_str()) {
                        Some("ready") => {
                            self.panel_data.catalog.detail = Some(value);
                            self.panel_data.catalog.detail_loading = false;
                        }
                        Some("error") | Some("idle") => {
                            self.panel_data.catalog.detail_loading = false;
                        }
                        _ => {}
                    }
                }
            }
            Some(gameui::Panel::Mods { online: false, .. }) => {
                if let Some(value) = self.core.mods_snapshot() {
                    self.panel_data.mods = Some(value);
                }
            }
            Some(gameui::Panel::Saves { save_name, backups_open }) => {
                if let Some(value) = self.core.saves_snapshot() {
                    self.panel_data.saves = Some(value);
                }
                if save_name.is_empty()
                    && let Some(first) = self
                        .panel_data
                        .saves
                        .as_ref()
                        .and_then(|root| root.get("saves"))
                        .and_then(|v| v.as_array())
                        .and_then(|items| items.first())
                        .and_then(|entry| entry.get("saveName"))
                        .and_then(|v| v.as_str())
                        .map(|name| name.to_string())
                {
                    self.panel_data.panel = Some(gameui::Panel::Saves {
                        save_name: first,
                        backups_open,
                    });
                } else if backups_open {
                    if let Some(value) = self.core.save_backups(&save_name) {
                        self.panel_data.save_backups = Some(value);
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
            Some(gameui::Panel::Controller { port, capturing }) => {
                if let Some(value) = self.core.binds_snapshot() {
                    self.panel_data.binds = Some(value);
                }
                if let Some(action_idx) = capturing {
                    if sched.held_keys.contains(&PhysicalKey::Escape) {
                        self.panel_data.panel = Some(gameui::Panel::Controller {
                            port,
                            capturing: None,
                        });
                    } else if let Some(pad) = sched.gamepads.first() {
                        let pressed = pad
                            .pressed
                            .iter()
                            .find(|button| !self.prev_pad.contains(button));
                        if let Some(button) = pressed {
                            let value = sdl_button(*button);
                            self.core.bind_set(port as i32, action_idx as i32, value);
                            self.panel_data.panel = Some(gameui::Panel::Controller {
                                port,
                                capturing: None,
                            });
                        }
                    }
                }
            }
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
            Some(gameui::Panel::Console) | None => {}
        }
        if self.panel_data.menu_open
            && self.panel_data.panel.is_none()
            && let Some(value) = self.core.settings_snapshot()
        {
            self.panel_data.settings = Some(value);
        }
    }

    fn poll_prelaunch_info(&mut self) {
        if !self.core_initialized || self.frame_no % 5 != 0 {
            return;
        }
        if !self.prelaunch && !self.panel_data.menu_open {
            return;
        }
        let Some(info) = self.core.prelaunch_info() else {
            return;
        };
        let text = |key: &str| {
            info.get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let flag = |key: &str| info.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        let validation = info.get("validation").and_then(|v| v.as_i64()).unwrap_or(0);
        let pending_validation = info
            .get("pendingValidation")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let configured = text("configuredDiscPath");
        let active = text("activeDiscPath");
        let pending = text("pendingDiscPath");
        let status = if !pending.is_empty() {
            3
        } else if flag("restartPending") {
            6
        } else if configured.is_empty() && active.is_empty() {
            0
        } else if flag("configuredDiscCanLaunch") {
            1
        } else if validation == 6 {
            3
        } else if (1..=4).contains(&validation) {
            4
        } else {
            5
        };
        self.ui_state.disc_status.set(status as i32);
        self.ui_state.disc_detail.replace(text("discDetail"));
        self.ui_state.validation.set(validation as i32);
        self.ui_state.pending_validation.set(pending_validation as i32);
        self.ui_state.pending_disc_path.replace(pending.clone());
        self.ui_state.error_string.replace(text("errorString"));
        self.ui_state.language_notice.set(flag("languageNotice"));
        self.ui_state.lang_unavailable.replace(text("langUnavailable"));
        self.ui_state.lang_current.replace(text("langCurrent"));
        self.ui_state.restart_pending.set(flag("restartPending"));
        self.ui_state.current_mode.replace(text("currentMode"));
        self.ui_state.can_cycle.set(flag("canCycleModes"));
        self.ui_state.mods_ready.set(flag("modsInitialized"));
        if let Some(modes) = info.get("modes").and_then(|v| v.as_array()) {
            self.ui_state.modes.replace(
                modes
                    .iter()
                    .map(|mode| {
                        (
                            mode.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                            mode.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        )
                    })
                    .collect(),
            );
        }
        if !self.prelaunch || self.panel_data.panel.is_some() || self.panel_data.modal.is_some() {
            return;
        }
        let error_string = text("errorString");
        let candidate = if !pending.is_empty() {
            Some((
                format!("mismatch:{pending}"),
                gameui::Modal {
                    title: "Disc Verification".to_string(),
                    body: if error_string.is_empty() {
                        "The selected disc image did not pass hash verification. It may be corrupt or modified."
                            .to_string()
                    } else {
                        error_string.clone()
                    },
                    actions: vec![
                        (
                            "Use Anyway".to_string(),
                            gameui::PanelAction::ConfirmMismatch,
                        ),
                        (
                            "Select Disc".to_string(),
                            gameui::PanelAction::DiscPick,
                        ),
                        ("Cancel".to_string(), gameui::PanelAction::ModalClose),
                    ],
                },
            ))
        } else if flag("languageNotice") {
            Some((
                format!("lang:{}", text("langUnavailable")),
                gameui::Modal {
                    title: "Language Notice".to_string(),
                    body: format!(
                        "{} is not available in this disc. Language set to {}.",
                        text("langUnavailable"),
                        text("langCurrent")
                    ),
                    actions: vec![("OK".to_string(), gameui::PanelAction::ModalClose)],
                },
            ))
        } else if flag("restartPending") {
            Some((
                "restart".to_string(),
                gameui::Modal {
                    title: "Restart Required".to_string(),
                    body: "Dusklight must restart to apply changes.".to_string(),
                    actions: vec![
                        (
                            "Restart to Menu".to_string(),
                            gameui::PanelAction::RestartToMenu,
                        ),
                        ("Cancel".to_string(), gameui::PanelAction::ModalClose),
                    ],
                },
            ))
        } else if status == 4 && !error_string.is_empty() {
            Some((
                format!("error:{error_string}"),
                gameui::Modal {
                    title: "Disc Error".to_string(),
                    body: error_string.clone(),
                    actions: vec![
                        ("Select Disc".to_string(), gameui::PanelAction::DiscPick),
                        ("OK".to_string(), gameui::PanelAction::ModalClose),
                    ],
                },
            ))
        } else {
            None
        };
        if let Some((key, modal)) = candidate
            && key != self.prelaunch_modal_key
        {
            self.prelaunch_modal_key = key;
            self.panel_data.modal = Some(modal);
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

    fn handle_synthetic(&mut self, key: &str) -> bool {
        if !key.starts_with("__") {
            return false;
        }
        match key {
            "__noop" => {}
            "__playVanilla" => {
                self.panel_data.modal = None;
                if self.core.prelaunch_try_play() == 1 {
                    self.prelaunch = false;
                }
            }
            "__restartToMenu" => {
                self.confirm_modal(
                    "Restart to Menu",
                    "Restart Dusklight to the main menu?",
                    gameui::PanelAction::RestartToMenu,
                );
            }
            "__fpsCycle" => {
                if !self.setting_bool("game.enableFpsOverlay") {
                    self.apply_setting("game.enableFpsOverlay", serde_json::json!(true));
                } else if self.setting_i64("game.fpsOverlayCorner") < 3 {
                    let corner = self.setting_i64("game.fpsOverlayCorner") + 1;
                    self.apply_setting("game.fpsOverlayCorner", serde_json::json!(corner));
                } else {
                    self.apply_setting("game.enableFpsOverlay", serde_json::json!(false));
                    self.apply_setting("game.fpsOverlayCorner", serde_json::json!(0));
                }
                if let Some(value) = self.core.settings_snapshot() {
                    self.panel_data.settings = Some(value);
                }
            }
            "__notifCycle" => {
                let ach = self.setting_bool("game.enableAchievementToasts");
                let ctl = self.setting_bool("game.enableControllerToasts");
                let (next_ach, next_ctl) = match (ach, ctl) {
                    (true, true) => (true, false),
                    (true, false) => (false, true),
                    (false, true) => (false, false),
                    _ => (true, true),
                };
                self.apply_setting(
                    "game.enableAchievementToasts",
                    serde_json::json!(next_ach),
                );
                self.apply_setting(
                    "game.enableControllerToasts",
                    serde_json::json!(next_ctl),
                );
                if let Some(value) = self.core.settings_snapshot() {
                    self.panel_data.settings = Some(value);
                }
            }
            "__sentryToggle" => {
                self.core.sentry_set(self.core.sentry_get() != 1);
                self.refresh_sentry();
            }
            "__openDataFolder" => {
                self.core.open_data_path();
            }
            "__catalogSortCycle" => {
                self.panel_data.catalog.sort =
                    (self.panel_data.catalog.sort + 1).rem_euclid(6);
                self.panel_data.catalog.page_num = 1;
                self.fetch_catalog();
            }
            "__catalogCategoryCycle" => {
                let slugs: Vec<String> = self
                    .panel_data
                    .catalog
                    .page
                    .as_ref()
                    .and_then(|page| page.get("categories"))
                    .and_then(|cats| cats.as_array())
                    .map(|cats| {
                        cats.iter()
                            .filter_map(|cat| cat.get("slug"))
                            .filter_map(|slug| slug.as_str())
                            .map(|slug| slug.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                if slugs.is_empty() {
                    self.fetch_catalog();
                } else {
                    let current = self.panel_data.catalog.category.clone();
                    let next = if current.is_empty() {
                        slugs[0].clone()
                    } else {
                        match slugs.iter().position(|slug| *slug == current) {
                            Some(index) if index + 1 < slugs.len() => slugs[index + 1].clone(),
                            Some(_) => String::new(),
                            None => slugs[0].clone(),
                        }
                    };
                    self.panel_data.catalog.category = next;
                    self.panel_data.catalog.page_num = 1;
                    self.fetch_catalog();
                }
            }
            "__catalogPageNext" => {
                let page_count = self
                    .panel_data
                    .catalog
                    .page
                    .as_ref()
                    .and_then(|page| page.get("pageCount"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1)
                    .max(1);
                let current = self.panel_data.catalog.page_num.max(1) as i64;
                self.panel_data.catalog.page_num = (current % page_count + 1) as i32;
                self.fetch_catalog();
            }
            "__warpInternal" => {
                if let Some(gameui::Panel::Warp { internal, .. }) = self.panel_data.panel {
                    let toggled = !internal;
                    if let Some(gameui::Panel::Warp {
                        region,
                        map,
                        room,
                        point,
                        layer,
                        ..
                    }) = self.panel_data.panel
                    {
                        self.panel_data.panel = Some(gameui::Panel::Warp {
                            region,
                            map,
                            room,
                            point,
                            layer,
                            internal: toggled,
                        });
                    }
                }
            }
            "__warpLayerUp" | "__warpLayerDown" => {
                if let Some(gameui::Panel::Warp {
                    region,
                    map,
                    room,
                    point,
                    layer,
                    internal,
                }) = self.panel_data.panel
                {
                    let delta = if key == "__warpLayerUp" { 1 } else { -1 };
                    self.panel_data.panel = Some(gameui::Panel::Warp {
                        region,
                        map,
                        room,
                        point,
                        layer: (layer + delta).clamp(-1, 15),
                        internal,
                    });
                }
            }
            "__editorPickBack" => {
                if let Some(gameui::Panel::EditorDev { tab, .. }) = self.panel_data.panel {
                    self.panel_data.panel = Some(gameui::Panel::EditorDev {
                        tab,
                        picking: None,
                    });
                }
            }
            "__editorDefaultSlots" => {
                self.core.editor_set_number("__slotDefaults", 0);
            }
            "__editorClearSlots" => {
                self.core.editor_set_number("__slotClear", 0);
            }
            _ => {
                if let Some(rest) = key.strip_prefix("__tab") {
                    if let Ok(tab) = rest.parse::<usize>()
                        && matches!(self.panel_data.panel, Some(gameui::Panel::Settings { .. }))
                    {
                        self.panel_data.panel = Some(gameui::Panel::Settings { tab });
                    }
                } else if let Some(rest) = key.strip_prefix("__editorTab") {
                    if let Ok(tab) = rest.parse::<usize>()
                        && let Some(gameui::Panel::EditorDev { .. }) = self.panel_data.panel
                    {
                        self.panel_data.panel = Some(gameui::Panel::EditorDev {
                            tab,
                            picking: None,
                        });
                    }
                } else if let Some(rest) = key.strip_prefix("__editorPick:") {
                    if let Some(gameui::Panel::EditorDev { tab, .. }) = self.panel_data.panel {
                        if let Some(text_key) = rest.strip_prefix("text:") {
                            let current = self
                                .panel_data
                                .editor
                                .as_ref()
                                .and_then(|snap| snap.get(text_key))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            self.panel_data.editor_text.borrow_mut().text = current;
                            self.panel_data.editor_text_key = text_key.to_string();
                        }
                        self.panel_data.panel = Some(gameui::Panel::EditorDev {
                            tab,
                            picking: Some(rest.to_string()),
                        });
                    }
                } else if let Some(group) = key.strip_prefix("__editorGroupAll:") {
                    let count = self.editor_group_count(group);
                    for index in 0..count {
                        let bridge_index = if group == "mirrors" { index + 1 } else { index };
                        self.core.editor_toggle_group(group, bridge_index, true);
                    }
                } else if let Some(group) = key.strip_prefix("__editorGroupNone:") {
                    let count = self.editor_group_count(group);
                    for index in 0..count {
                        let bridge_index = if group == "mirrors" { index + 1 } else { index };
                        self.core.editor_toggle_group(group, bridge_index, false);
                    }
                }
            }
        }
        true
    }

    fn process_panel_action(&mut self) {
        use gameui::PanelAction as A;
        let Some(action) = self.panel_data.pending.borrow_mut().take() else {
            return;
        };
        match action {
            A::ClosePanel => {
                self.panel_data.panel = None;
            }
            A::OpenPanel(panel) => self.open_panel(panel),
            A::SetSetting(key, value) => {
                if self.handle_synthetic(&key) {
                    return;
                }
                self.apply_setting(&key, value);
                if matches!(
                    self.panel_data.panel,
                    Some(gameui::Panel::Settings { .. } | gameui::Panel::Tuner)
                ) && let Some(snapshot) = self.core.settings_snapshot()
                {
                    self.panel_data.settings = Some(snapshot);
                }
            }
            A::DiscPick => {
                self.panel_data.modal = None;
                self.start_disc_pick();
            }
            A::EditTouchLayout => self.begin_touch_editor(),
            A::ToggleFullscreen => {
                let current = self.setting_bool("video.enableFullscreen");
                self.apply_setting("video.enableFullscreen", serde_json::json!(!current));
                if let Some(snapshot) = self.core.settings_snapshot() {
                    self.panel_data.settings = Some(snapshot);
                }
            }
            A::RestoreWindowSize => {
                self.apply_setting("video.enableFullscreen", serde_json::json!(false));
                if self.core_initialized {
                    self.core.restore_window_size();
                }
                if let Some(snapshot) = self.core.settings_snapshot() {
                    self.panel_data.settings = Some(snapshot);
                }
            }
            A::RestartToMenu => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Restart to Menu",
                        "Restart Dusklight to the main menu?",
                        A::RestartToMenu,
                    );
                } else {
                    self.panel_data.modal = None;
                    self.panel_data.panel = None;
                    self.panel_data.menu_open = false;
                    self.core.reset_to_prelaunch();
                    self.prelaunch = true;
                }
            }
            A::ResetGame => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Reset Game",
                        "Reset the game?",
                        A::ResetGame,
                    );
                } else {
                    self.panel_data.modal = None;
                    self.core.reset_game();
                }
            }
            A::QuitGame => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Quit Dusklight",
                        "Quit Dusklight?",
                        A::QuitGame,
                    );
                } else {
                    self.panel_data.modal = None;
                    self.core.quit_game();
                    self.core.shutdown();
                    repame_shell::Quit::default().request();
                }
            }
            A::ResetRun => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Reset Run",
                        "Reset speedrun data and restart the run?",
                        A::ResetRun,
                    );
                } else {
                    self.panel_data.modal = None;
                    self.core.reset_run();
                }
            }
            A::ModToggle(id, on) => self.core.mod_set_enabled(&id, on),
            A::ModUninstall(id) => {
                let _ = self.core.mod_uninstall(&id);
            }
            A::ModReload(id) => {
                let _ = self.core.mod_reload(&id);
            }
            A::ModInstallFile => {
                self.start_file_pick(FilePickKind::ModInstall);
            }
            A::QueueAction(key, queue_action) => self.core.queue_action(&key, queue_action),
            A::CatalogFetch => self.fetch_catalog(),
            A::CatalogDetail(id) => {
                self.core.catalog_detail_start(&id);
                self.panel_data.catalog.detail = None;
                self.panel_data.catalog.detail_loading = true;
            }
            A::CatalogInstall => {
                self.core.catalog_install();
            }
            A::SaveDelete(name) => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal("Delete Save", "Delete this save file?", A::SaveDelete(name));
                } else {
                    self.panel_data.modal = None;
                    self.core.save_delete(&name);
                }
            }
            A::SaveExport(name) => {
                if let Some(dir) = disc::files_dir() {
                    let temp = dir.join("dusk-export.zip");
                    let ok = self
                        .core
                        .save_export(&name, false, &temp.to_string_lossy())
                        .and_then(|v| v.get("ok").and_then(|x| x.as_bool()))
                        .unwrap_or(false);
                    if ok {
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.save_export_rx = Some(rx);
                        disc::spawn_save_target(tx, format!("{name}.zip"), temp);
                    } else {
                        ui::log_control("save export failed");
                    }
                }
            }
            A::SaveImport(name) => {
                self.start_file_pick(FilePickKind::SaveImport(name));
            }
            A::SaveBackupCreate(name) => {
                self.core.save_backup_create(&name);
            }
            A::SaveBackupRestore(name, path) => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Restore Backup",
                        "Restore this backup? The current save will be overwritten.",
                        A::SaveBackupRestore(name, path),
                    );
                } else {
                    self.panel_data.modal = None;
                    self.core.save_backup_restore(&name, &path);
                }
            }
            A::SaveBackupDelete(path) => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Delete Backup",
                        "Delete this backup?",
                        A::SaveBackupDelete(path),
                    );
                } else {
                    self.panel_data.modal = None;
                    let name = match &self.panel_data.panel {
                        Some(gameui::Panel::Saves { save_name, .. }) => save_name.clone(),
                        _ => String::new(),
                    };
                    self.core.save_backup_delete(&name, &path);
                }
            }
            A::LogsClear => {
                self.core.logs_clear();
                self.panel_data.logs.clear();
            }
            A::ConsoleExec(text) => {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    let lines = self.core.console_exec(&text);
                    self.panel_data.console_lines.push(format!("> {text}"));
                    self.panel_data.console_lines.extend(lines);
                    self.panel_data.console_input.borrow_mut().text.clear();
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
                        self.core.warp_go(&file, point_value as i32, room_no as i32, layer);
                    }
                }
                self.panel_data.panel = None;
                self.panel_data.menu_open = false;
            }
            A::BindCaptureStart(action_idx) => {
                if let Some(gameui::Panel::Controller { port, .. }) = self.panel_data.panel {
                    self.panel_data.panel = Some(gameui::Panel::Controller {
                        port,
                        capturing: Some(action_idx),
                    });
                }
            }
            A::BindClearPort(port) => {
                self.core.bind_clear_port(port as i32);
            }
            A::AchievementClear(key) => self.core.achievement_clear(&key),
            A::AchievementsClearAll => {
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Clear Achievements",
                        "Clear all achievements?",
                        A::AchievementsClearAll,
                    );
                } else {
                    self.panel_data.modal = None;
                    self.core.achievements_clear();
                }
            }
            A::EditorSetNumber(key, value) => {
                self.core.editor_set_number(&key, value);
            }
            A::EditorSetString(key, value) => {
                self.core.editor_set_string(&key, &value);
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
                self.core.editor_set_bool(&key, value);
            }
            A::EditorToggleGroup(group, index, on) => {
                self.core.editor_toggle_group(&group, index, on);
            }
            A::EditorItemBit(item_id, on) => {
                self.core.editor_item_bit(item_id, on);
            }
            A::EditorItemsAll(owned) => self.core.editor_items_all(owned),
            A::EditorBugToggle(species, field, on) => {
                self.core.editor_bug_toggle(species, field, on);
            }
            A::EditorPick(key, _) => {
                if let Some(gameui::Panel::EditorDev { tab, .. }) = self.panel_data.panel {
                    self.panel_data.panel = Some(gameui::Panel::EditorDev {
                        tab,
                        picking: Some(key),
                    });
                }
            }
            A::MenuBarToggle => {
                self.panel_data.menu_open = !self.panel_data.menu_open;
            }
            A::ConfirmMismatch => {
                let pending = self.ui_state.pending_disc_path.borrow().clone();
                if self.core.prelaunch_confirm_mismatch() && !pending.is_empty() {
                    disc::remember(&std::path::PathBuf::from(&pending));
                    set_env("DUSK_DISC_PATH", &pending);
                }
                self.panel_data.modal = None;
            }
            A::ModalClose => {
                self.panel_data.modal = None;
            }
        }
    }

    fn act(&mut self, action: ui::Action) {
        match action {
            ui::Action::SelectDiscOrPlay => {
                ui::log_control("confirm 0");
                match self.ui_state.disc_status.get() {
                    0 => self.start_disc_pick(),
                    2 => {}
                    3 => {
                        if self.panel_data.modal.is_none() {
                            let body = self.ui_state.error_string.borrow().clone();
                            self.panel_data.modal = Some(gameui::Modal {
                                title: "Disc Verification".to_string(),
                                body: if body.is_empty() {
                                    "The selected disc image did not pass hash verification."
                                        .to_string()
                                } else {
                                    body
                                },
                                actions: vec![
                                    (
                                        "Use Anyway".to_string(),
                                        gameui::PanelAction::ConfirmMismatch,
                                    ),
                                    (
                                        "Select Disc".to_string(),
                                        gameui::PanelAction::DiscPick,
                                    ),
                                    ("Cancel".to_string(), gameui::PanelAction::ModalClose),
                                ],
                            });
                            self.prelaunch_modal_key =
                                format!("mismatch:{}", self.ui_state.pending_disc_path.borrow());
                        }
                    }
                    4 => {
                        if self.panel_data.modal.is_none() {
                            let body = self.ui_state.error_string.borrow().clone();
                            self.panel_data.modal = Some(gameui::Modal {
                                title: "Disc Error".to_string(),
                                body: if body.is_empty() {
                                    "Disc unavailable.".to_string()
                                } else {
                                    body
                                },
                                actions: vec![
                                    (
                                        "Select Disc".to_string(),
                                        gameui::PanelAction::DiscPick,
                                    ),
                                    ("OK".to_string(), gameui::PanelAction::ModalClose),
                                ],
                            });
                        }
                    }
                    _ => {
                        if self.core_initialized {
                            match self.core.prelaunch_try_play() {
                                1 => self.prelaunch = false,
                                2 => {
                                    self.panel_data.modal = Some(gameui::Modal {
                                        title: "Game Mode".to_string(),
                                        body: "The selected game mode failed to start. Reset to Vanilla?"
                                            .to_string(),
                                        actions: vec![
                                            (
                                                "Play Vanilla".to_string(),
                                                gameui::PanelAction::SetSetting(
                                                    "__playVanilla".to_string(),
                                                    serde_json::json!(true),
                                                ),
                                            ),
                                            (
                                                "Cancel".to_string(),
                                                gameui::PanelAction::ModalClose,
                                            ),
                                        ],
                                    });
                                }
                                _ => {}
                            }
                        } else {
                            self.prelaunch = false;
                        }
                    }
                }
            }
            ui::Action::CycleModePrev => {
                if self.core_initialized {
                    self.core.prelaunch_cycle_mode(-1);
                }
            }
            ui::Action::CycleModeNext => {
                if self.core_initialized {
                    self.core.prelaunch_cycle_mode(1);
                }
            }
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
                self.core.touch_layout_commit();
                self.editor = None;
            }
            ui::Action::EditorCancel => {
                ui::log_control("editor cancel");
                self.core.touch_layout_cancel();
                self.editor = None;
            }
            ui::Action::EditorReset => {
                let confirm = self.editor.as_ref().is_some_and(|editor| editor.confirm_reset);
                if confirm {
                    ui::log_control("editor reset");
                    self.core.touch_layout_reset_working();
                    if let Some(editor) = self.editor.as_mut() {
                        editor.entries = self.core.touch_layout_all();
                        editor.selected = None;
                        editor.drag = None;
                        editor.confirm_reset = false;
                    }
                } else if let Some(editor) = self.editor.as_mut() {
                    editor.confirm_reset = true;
                }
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
                if self.panel_data.modal.is_none() {
                    self.confirm_modal(
                        "Quit Dusklight",
                        "Quit Dusklight?",
                        gameui::PanelAction::QuitGame,
                    );
                }
            }
            ui::Action::Close => {
                if self.panel_data.modal.is_some() {
                    self.panel_data.modal = None;
                } else if self.panel_data.panel.is_some() {
                    self.close_panel();
                } else if self.panel_data.menu_open {
                    self.panel_data.menu_open = false;
                } else {
                    ui::log_control("back");
                }
            }
            ui::Action::Menu => {
                if !self.prelaunch && self.core_initialized {
                    self.panel_data.menu_open = !self.panel_data.menu_open;
                    if self.panel_data.menu_open {
                        self.panel_data.panel = None;
                    }
                }
                ui::log_control("menu");
            }
        }
    }

    fn nav(&mut self, action: nav::NavAction) {
        match action {
            nav::NavAction::Focus(step) => {
                let focus = (self.ui_state.focus.get() as isize + step as isize).rem_euclid(4)
                    as usize;
                self.ui_state.focus.set(focus);
                ui::log_control(&format!("focus {focus}"));
            }
            nav::NavAction::Confirm => {
                if self.prelaunch
                    && self.panel_data.panel.is_none()
                    && self.panel_data.modal.is_none()
                {
                    let focus = self.ui_state.focus.get();
                    self.ui_state.activation.set(Some(ui::LAUNCHER_ACTIONS[focus]));
                }
            }
            nav::NavAction::Back => {
                self.act(ui::Action::Close);
            }
            nav::NavAction::Menu => {
                self.act(ui::Action::Menu);
            }
        }
    }

    fn close_panel(&mut self) -> bool {
        if self.panel_data.panel.is_none() {
            return false;
        }
        self.panel_data.panel = None;
        true
    }

    fn view(&mut self, sched: &Scheduler, ctx: &repose_core::RenderContext) -> View {
        repose_core::request_frame();
        let scale = sched.scale.max(1e-6);
        self.panel_data.dp_size = (
            sched.size.0 as f32 / scale,
            sched.size.1 as f32 / scale,
        );
        let mut overlays: Vec<View> = vec![];
        if self.panel_data.panel.is_some() {
            overlays.push(gameui::panel_view(&self.panel_data));
        }
        if let Some(modal) = &self.panel_data.modal {
            overlays.push(gameui::modal_view(modal, &self.panel_data.pending));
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
                ui::view(ctx, sched, assets, &self.ui_state, elapsed)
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
                GameViewport::new(self.frame.clone(), self.screen_size.clone()),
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
                if !self.panel_data.toasts.is_empty()
                    && self.panel_data.panel.is_none()
                    && self.panel_data.modal.is_none()
                {
                    children.push(
                        Box(Modifier::new()
                            .fill_max_size()
                            .content_alignment(Alignment::TopEnd))
                        .child(gameui::toasts_view(&self.panel_data)),
                    );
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
        let staging = self.staging.clone();
        let panel_state = self.ui_state.panel.clone();
        let prelaunch = self.prelaunch;
        let scale = sched.scale;
        let touch = move |event: PointerEvent| {
            if event.kind != PointerKind::Touch {
                return;
            }
            if !prelaunch {
                let dp = glam::Vec2::new(
                    event.window_position.x / scale.max(1e-6),
                    event.window_position.y / scale.max(1e-6),
                );
                let mut staged = staging.borrow_mut();
                match event.event {
                    PointerEventKind::Down(_) => staged.touch_down(event.id.0, dp),
                    PointerEventKind::Move => staged.touch_move(event.id.0, dp),
                    PointerEventKind::Up(_) | PointerEventKind::Cancel => {
                        staged.touch_up(event.id.0);
                    }
                    _ => {}
                }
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
        self.core.shutdown();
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

    let mut host = None;
    move |sched: &mut Scheduler, ctx: &repose_core::RenderContext| {
        if remember && sched.size != last_size.get() {
            last_size.set(sched.size);
            size_saver.save(sched.size.0, sched.size.1);
        }
        let host = host.get_or_insert_with(|| {
            let size = if cfg!(feature = "real-core") { sched.size } else { (640, 360) };
            Host::new(env_u32("DUSK_FRAME_WIDTH", size.0), env_u32("DUSK_FRAME_HEIGHT", size.1))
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

/// A backgrounded app must stop the output device itself: SDL's logical
/// pause leaves the hardware stream running.
fn watch_audio_pause() {
    use repame_shell::portal::lifecycle::AppLifecycle;

    repame_shell::portal::lifecycle::watch();
    audio::set_paused(repame_shell::portal::lifecycle::backgrounded());
    repame_shell::portal::lifecycle::add_listener(Box::new(move |state| {
        audio::set_paused(state == AppLifecycle::Background);
    }));
}

#[cfg(not(target_os = "android"))]
pub fn run() -> anyhow::Result<()> {
    watch_audio_pause();
    let (width, height) = remembered_size();
    repame_shell::run_desktop("Dusklight - Repose host", (width, height), root_factory())
}

#[cfg(target_os = "android")]
pub fn run_android(app: winit::platform::android::activity::AndroidApp) -> anyhow::Result<()> {
    // SAFETY: the VM and activity pointers come from the Android runtime and
    // stay valid for the process lifetime.
    unsafe {
        rlobkit_dialogs::init_with_android_context(app.vm_as_ptr(), app.activity_as_ptr());
    }
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    watch_audio_pause();
    repame_shell::run_android(app, root_factory())
}

/// Pauses the host-owned output device. Called from the activity's
/// onPause/onResume, because the runner's lifecycle queue is never dispatched
/// while the app is suspended, which is the only moment it matters.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeAudioPaused(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    paused: i32,
) {
    audio::set_paused(paused != 0);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = run_android(app) {
        eprintln!("Dusklight host failed: {error:?}");
    }
}
