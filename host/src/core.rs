#[cfg(feature = "real-core")]
use crate::abi::HostInput;
#[cfg(not(feature = "real-core"))]
use crate::abi::{self, HostInput};

use console_host::Game;

pub trait Core: Game {
    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> { None }
    fn set_touch_layout(&self, _layout: Option<&crate::touch::TouchSnapshot>) {}
    fn touch_icon(&self, _which: u32) -> Option<(u64, u32, u32, Vec<u8>)> { None }
    fn settings_changed(&self, _changes: &crate::preferences::Changes) {}
    fn touch_context(&self) -> crate::touch::Context { Default::default() }
    fn gestures(&self, _events: crate::touch::Gestures) {}
    fn reset_run(&self) {}
    fn console_exec(&self, _cmd: String) {}
    fn console_lines(&self) -> Vec<String> { Vec::new() }
    fn console_history(&self) -> Vec<String> { Vec::new() }
    fn logs_tail(&self, _count: i32) -> Option<serde_json::Value> { None }
    fn logs_clear(&self) {}
    fn warp_stages(&self) -> Option<serde_json::Value> { None }
    fn warp_go(&self, _file: String, _point: i32, _room: i32, _layer: i32) {}
    fn achievements_snapshot(&self) -> Option<serde_json::Value> { None }
    fn achievement_clear(&self, _key: &str) {}
    fn achievements_clear(&self) {}
    fn speedrun_active(&self) -> bool { false }
    fn reset_game(&self, _prelaunch: bool) {}
    fn sentry_available(&self) -> bool { false }
    fn sentry_get(&self) -> i32 { -1 }
    fn sentry_set(&self, _on: bool) {}
    fn editor_snapshot(&self) -> Option<serde_json::Value> { None }
    fn editor_set_string(&self, _key: String, _value: String) {}
    fn editor_set_number(&self, _key: String, _value: i64) {}
    fn editor_set_bool(&self, _key: String, _value: bool) {}
    fn editor_toggle_group(&self, _group: String, _index: i32, _on: bool) {}
    fn editor_item_bit(&self, _item_id: i32, _on: bool) {}
    fn editor_items_all(&self, _owned: bool) {}
    fn editor_bug_toggle(&self, _species: i32, _field: i32, _on: bool) {}
    fn open_data_path(&self) {}
    fn restore_window_size(&self) {}
    fn action_bindings(&self, _pressed: &[u16; 4], _available: &[u16; 4]) {}
    fn set_safe_insets(&self, _left: i32, _top: i32, _right: i32, _bottom: i32) {}
    fn set_virtual_pads(&self, _pads: &[Option<console_input::PadStatus>; 4]) {}
}

fn log_core_state(input: &HostInput) {
    static LAST: std::sync::Mutex<(u32, i8, i8, u8, u8)> =
        std::sync::Mutex::new((0, 0, 0, 0, 0));
    let state = (
        input.buttons,
        input.stick_x,
        input.stick_y,
        input.trigger_l,
        input.trigger_r,
    );
    if let Ok(path) = std::env::var("DUSK_CORE_STATE_LOG") {
        if let Ok(mut last) = LAST.lock() {
            if *last != state {
                *last = state;
                use std::io::Write;
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                {
                    let _ = writeln!(
                        file,
                        "buttons={} stick_x={} stick_y={} trigger_l={} trigger_r={}",
                        state.0, state.1, state.2, state.3, state.4
                    );
                }
            }
        }
    }
}

#[cfg(not(feature = "real-core"))]
pub struct MockCore {
    width: u32,
    height: u32,
    ticks: u64,
}

#[cfg(not(feature = "real-core"))]
impl Default for MockCore {
    fn default() -> Self {
        Self {
            width: 640,
            height: 360,
            ticks: 0,
        }
    }
}

#[cfg(not(feature = "real-core"))]
impl Core for MockCore {}

#[cfg(not(feature = "real-core"))]
impl Game for MockCore {
    fn init(&mut self, width: u32, height: u32, disc: &std::path::Path) {
        self.width = width.max(1);
        self.height = height.max(1);
    }

    fn tick(&mut self, input: &HostInput, _dt_secs: f64) {
        log_core_state(input);
        if input.focused != 0 && input.pressed(abi::BUTTON_A) {
            self.ticks = self.ticks.wrapping_add(2);
        } else {
            self.ticks = self.ticks.wrapping_add(1);
        }
    }

    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32) {
        let width = self.width;
        let height = self.height;
        out.resize((width as usize) * (height as usize) * 4, 0);
        let phase = (self.ticks % 256) as u32;
        for y in 0..height {
            for x in 0..width {
                let cell = ((x / 32 + y / 32 + phase / 8) & 1) != 0;
                let i = ((y as usize) * (width as usize) + (x as usize)) * 4;
                out[i] = if cell { 24 } else { 208 };
                out[i + 1] = if cell { 30 } else { 92 };
                out[i + 2] = if cell { 42 } else { 116 };
                out[i + 3] = 255;
            }
        }
        (width, height)
    }

    fn shutdown(&mut self) {}
}

#[cfg(feature = "real-core")]
pub struct LinkedCore {
    width: u32,
    height: u32,
}

#[cfg(feature = "real-core")]
impl LinkedCore {
    pub fn new() -> Self {
        Self { width: 1, height: 1 }
    }
}

#[cfg(feature = "real-core")]
impl Default for LinkedCore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "real-core")]
impl Game for LinkedCore {
    fn init(&mut self, width: u32, height: u32, disc: &std::path::Path) {
        self.width = width.max(1);
        self.height = height.max(1);
        crate::bridge::init(self.width, self.height, disc);
    }

    fn tick(&mut self, input: &HostInput, _dt_secs: f64) {
        log_core_state(input);
        crate::bridge::tick(input);
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        crate::bridge::resize(width, height);
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn frame(&mut self, out: &mut Vec<u8>) -> (u32, u32) {
        let (width, height) = crate::bridge::frame_size();
        if width != 0 && height != 0 {
            self.width = width;
            self.height = height;
        }
        out.resize((self.width as usize) * (self.height as usize) * 4, 0);
        crate::bridge::frame_into(out, self.width, self.height);
        (self.width, self.height)
    }

    fn shutdown(&mut self) {
        crate::bridge::shutdown();
    }

    fn pause(&self, paused: bool) {
        crate::bridge::pause(paused);
    }

    fn audio(&self) -> Option<console_host::audio::Source> {
        Some(console_host::audio::Source {
            channels: crate::game_api::audio_channels().try_into().ok()?,
            sample_rate: 48000,
            fill: |data, channels| {
                let frames = data.len() / channels as usize;
                crate::game_api::audio_fill(data.as_mut_ptr(), frames as u32, channels as u32);
            },
        })
    }

    fn gyro(&mut self, angular_velocity: glam::Vec3) {
        crate::bridge::gyro(angular_velocity);
    }

    fn accel(&mut self, acceleration: glam::Vec3) {
        crate::bridge::accel(acceleration);
    }

    fn finished(&self) -> bool {
        crate::bridge::finished()
    }
}

#[cfg(feature = "real-core")]
impl Core for LinkedCore {
    fn touch_snapshot(&self) -> Option<crate::touch::TouchSnapshot> {
        crate::bridge::controls::touch_snapshot()
    }

    fn set_touch_layout(&self, layout: Option<&crate::touch::TouchSnapshot>) {
        crate::bridge::controls::set_layout(layout);
    }

    fn touch_icon(&self, which: u32) -> Option<(u64, u32, u32, Vec<u8>)> {
        crate::bridge::controls::touch_icon(which)
    }

    fn open_data_path(&self) {
        let _ = crate::game_api::open_data_path();
    }

    fn restore_window_size(&self) {
        crate::game_api::restore_window_size();
    }

    fn action_bindings(&self, pressed: &[u16; 4], available: &[u16; 4]) {
        crate::bridge::action_bindings(pressed, available);
    }

    fn set_safe_insets(&self, left: i32, top: i32, right: i32, bottom: i32) {
        crate::bridge::set_safe_insets(left, top, right, bottom);
    }

    fn set_virtual_pads(&self, pads: &[Option<console_input::PadStatus>; 4]) {
        crate::bridge::set_virtual_pads(pads);
    }

    fn settings_changed(&self, changes: &crate::preferences::Changes) {
        crate::game_api::queue_settings(changes);
    }

    fn touch_context(&self) -> crate::touch::Context {
        crate::bridge::touch_context()
    }

    fn gestures(&self, events: crate::touch::Gestures) {
        crate::bridge::gestures(events);
    }

    fn console_exec(&self, cmd: String) {
        crate::bridge::console_exec(cmd)
    }

    fn console_lines(&self) -> Vec<String> {
        crate::bridge::console_lines()
    }

    fn console_history(&self) -> Vec<String> {
        crate::game_api::console_history()
    }

    fn logs_tail(&self, count: i32) -> Option<serde_json::Value> {
        crate::game_api::logs_tail(count)
    }

    fn logs_clear(&self) {
        crate::game_api::logs_clear();
    }

    fn warp_stages(&self) -> Option<serde_json::Value> {
        crate::game_api::warp_stages()
    }

    fn warp_go(&self, file: String, point: i32, room: i32, layer: i32) {
        crate::bridge::defer(move || { crate::game_api::warp_go(&file, point, room, layer); });
    }

    fn achievements_snapshot(&self) -> Option<serde_json::Value> {
        crate::bridge::achievements_snapshot()
    }

    fn achievement_clear(&self, key: &str) {
        let key = key.to_owned();
        crate::bridge::defer(move || crate::game_api::achievement_clear(&key));
    }

    fn achievements_clear(&self) {
        crate::bridge::defer(crate::game_api::achievements_clear);
    }

    fn speedrun_active(&self) -> bool {
        crate::game_api::speedrun_active()
    }

    fn reset_game(&self, prelaunch: bool) {
        crate::bridge::request_reset(prelaunch);
    }

    fn reset_run(&self) {
        crate::bridge::defer(|| { crate::game_api::speedrun_reset_run(); });
    }

    fn sentry_available(&self) -> bool {
        crate::game_api::sentry_available()
    }

    fn sentry_get(&self) -> i32 {
        crate::game_api::sentry_get()
    }

    fn sentry_set(&self, on: bool) {
        crate::game_api::sentry_set(on);
    }

    fn editor_snapshot(&self) -> Option<serde_json::Value> {
        crate::bridge::editor_snapshot()
    }

    fn editor_set_string(&self, key: String, value: String) {
        crate::bridge::defer(move || { crate::editor::set_string(&key, &value); });
    }

    fn editor_set_number(&self, key: String, value: i64) {
        crate::bridge::defer(move || { crate::editor::set_number(&key, value); });
    }

    fn editor_set_bool(&self, key: String, value: bool) {
        crate::bridge::defer(move || { crate::editor::set_bool(&key, value); });
    }

    fn editor_toggle_group(&self, group: String, index: i32, on: bool) {
        crate::bridge::defer(move || { crate::editor::toggle_group(&group, index, on); });
    }

    fn editor_item_bit(&self, item_id: i32, on: bool) {
        crate::bridge::defer(move || { crate::editor::item_bit(item_id, on); });
    }

    fn editor_items_all(&self, owned: bool) {
        crate::bridge::defer(move || crate::editor::items_all(owned));
    }

    fn editor_bug_toggle(&self, species: i32, field: i32, on: bool) {
        crate::bridge::defer(move || { crate::editor::bug_toggle(species, field, on); });
    }
}

#[cfg(not(feature = "real-core"))]
pub fn default_core() -> MockCore {
    MockCore::default()
}

#[cfg(feature = "real-core")]
pub fn default_core() -> LinkedCore {
    LinkedCore::new()
}
