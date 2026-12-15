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
use repose_core::{Modifier, View};
use repame_shell::MotionSource;
use repose_render_wgpu::Callback;
use repose_ui::{ViewExt, ZStack};
use web_time::Instant;

mod abi;
mod assets;
mod audio;
mod core;
mod disc;
mod input;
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

#[derive(Clone, Copy)]
enum OverlayKind {
    Stick,
    Button(u32),
}

const TICK: Duration = Duration::from_nanos(1_000_000_000 / 30);
const MAX_CATCHUP: Duration = Duration::from_millis(250);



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
    overlay_contacts: std::collections::HashMap<u64, OverlayKind>,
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
            overlay_contacts: std::collections::HashMap::new(),
            screen_size: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            applied_scale: 0,
            last_aspect_sent: -99,
            saved_settings: loaded_settings,
        };
        host.ui_state.render_scale.set(loaded_settings.scale_mode);
        host.ui_state.aspect.set(loaded_settings.aspect);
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
        self.poll_disc_pick();
        self.apply_settings();
        self.ui_state.focused.set(sched.window_focused);
        let force_focus = std::env::var_os("DUSK_IGNORE_FOCUS").is_some();
        self.input = input::sample(sched, &mut self.pointer, force_focus);
        input::apply_injected_pad(&mut self.input, &self.injected_pad);
        self.input.buttons |= self.ui_state.touch_buttons.get() as u32;
        if self.ui_state.stick_active.get() {
            let stick = self.ui_state.stick.get();
            self.input.stick_x = (stick[0].clamp(-1.0, 1.0) * 127.0) as i8;
            self.input.stick_y = (stick[1].clamp(-1.0, 1.0) * 127.0) as i8;
        }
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
        if self.prelaunch {
            return;
        }
        let (contacts, released) = {
            let mut staging = self.staging.borrow_mut();
            let contacts = staging.touch_contacts();
            let released = staging.take_touch_released();
            (contacts, released)
        };
        let layout = ui::overlay_layout(dp_w, dp_h);
        let classify = |x: f32, y: f32| -> Option<OverlayKind> {
            let dx = x - layout.stick_center.x;
            let dy = y - layout.stick_center.y;
            if dx * dx + dy * dy <= (layout.stick_radius + 16.0).powi(2) {
                return Some(OverlayKind::Stick);
            }
            for (bit, center, r) in layout.buttons {
                let dx = x - center.x;
                let dy = y - center.y;
                if dx * dx + dy * dy <= (r + 8.0).powi(2) {
                    return Some(OverlayKind::Button(bit));
                }
            }
            None
        };
        for contact in &contacts {
            let x = contact.pos.x * self.stage_ratio.0;
            let y = contact.pos.y * self.stage_ratio.1;
            let dp_x = contact.pos.x / scale;
            let dp_y = contact.pos.y / scale;
            self.touch_positions.insert(contact.id, (x, y));
            if contact.just_pressed {
                match classify(dp_x, dp_y) {
                    Some(kind) => {
                        self.overlay_contacts.insert(contact.id, kind);
                    }
                    None => self.core.touch(contact.id, 0, x, y),
                }
            }
            match self.overlay_contacts.get(&contact.id) {
                Some(OverlayKind::Stick) => {
                    let dx = (dp_x - layout.stick_center.x) / layout.stick_radius;
                    let dy = (dp_y - layout.stick_center.y) / layout.stick_radius;
                    let len = dx.hypot(dy);
                    let (vx, vy) = if len > 1.0 { (dx / len, dy / len) } else { (dx, dy) };
                    let dead = 0.12;
                    self.ui_state.stick.set(if len < dead { [0.0, 0.0] } else { [vx, vy] });
                    self.ui_state.stick_active.set(len >= dead);
                }
                Some(OverlayKind::Button(_)) => {}
                None => {
                    if !contact.just_pressed {
                        self.core.touch(contact.id, 1, x, y);
                    }
                }
            }
        }
        for id in released {
            if let Some(kind) = self.overlay_contacts.remove(&id) {
                if matches!(kind, OverlayKind::Stick)
                    && !self.overlay_contacts.values().any(|k| matches!(k, OverlayKind::Stick))
                {
                    self.ui_state.stick.set([0.0, 0.0]);
                    self.ui_state.stick_active.set(false);
                }
            } else if let Some((x, y)) = self.touch_positions.remove(&id) {
                self.core.touch(id, 2, x, y);
            }
        }
        let bits = self
            .overlay_contacts
            .values()
            .fold(0u32, |acc, kind| match kind {
                OverlayKind::Button(bit) => acc | bit,
                OverlayKind::Stick => acc,
            });
        self.ui_state.touch_buttons.set(bits as u16);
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
            }
            Ok(Ok(disc::DiscMsg::Ready(path))) => {
                self.disc_pick_rx = None;
                ui::log_control(&format!("disc picked {}", path.display()));
                disc::remember(&path);
                set_env("DUSK_DISC_PATH", &path.to_string_lossy());
                set_env("DUSK_DISC_STATUS", "good");
                if let Some(name) = path.file_name() {
                    set_env("DUSK_DISC_DETAIL", &name.to_string_lossy());
                }
            }
            Ok(Err(error)) => {
                self.disc_pick_rx = None;
                ui::log_control(&format!("disc pick ended: {error}"));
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

    fn act(&mut self, action: ui::Action) {
        match action {
            ui::Action::SelectDiscOrPlay => {
                ui::log_control("confirm 0");
                let status = std::env::var("DUSK_DISC_STATUS").unwrap_or_else(|_| "none".to_string());
                match status.as_str() {
                    "none" => self.start_disc_pick(),
                    "good" => self.prelaunch = false,
                    _ => {}
                }
            }
            ui::Action::SelectDisc => {
                ui::log_control("select disc");
                self.start_disc_pick();
            }
            ui::Action::Settings => {
                ui::log_control("confirm 1");
                *self.ui_state.panel.borrow_mut() = "settings".into();
            }
            ui::Action::Mods => {
                ui::log_control("confirm 2");
                *self.ui_state.panel.borrow_mut() = "mods".into();
            }
            ui::Action::Quit => {
                ui::log_control("confirm 3");
                self.core.shutdown();
                repame_shell::Quit::default().request();
            }
            ui::Action::Close => {
                if self.ui_state.panel.borrow().is_empty() {
                    ui::log_control("back");
                } else {
                    self.close_panel();
                }
            }
            ui::Action::Menu => {
                if !self.prelaunch && self.core_initialized {
                    self.core.toggle_menu();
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
                if self.prelaunch && self.ui_state.panel.borrow().is_empty() {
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
        let mut panel = self.ui_state.panel.borrow_mut();
        if panel.is_empty() {
            return false;
        }
        panel.clear();
        true
    }

    fn view(&mut self, sched: &Scheduler, ctx: &repose_core::RenderContext) -> View {
        repose_core::request_frame();
        let content = if self.prelaunch {
            let assets = self.ui_assets.get_or_insert_with(|| ui::Assets::load(ctx));
            let elapsed = self.intro_started_at.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
            ui::view(ctx, sched, assets, &self.ui_state, elapsed)
        } else {
            ZStack(Modifier::new().fill_max_size()).child(vec![
                Callback::embedded_view(
                    Modifier::new().fill_max_size(),
                    GameViewport::new(self.frame.clone(), self.screen_size.clone()),
                ),
                ui::touch_overlay(
                    &self.ui_state,
                    sched.size.0 as f32 / sched.scale,
                    sched.size.1 as f32 / sched.scale,
                ),
            ])
        };
        let tracker = self.touch_menu.clone();
        let pending = self.touch_menu_pending.clone();
        let staging = self.staging.clone();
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
            if tracker.borrow_mut().event(
                event.id.0,
                event.event,
                event.window_position,
                scale,
                Instant::now(),
            ) {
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
