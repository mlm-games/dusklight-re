use crate::controller::{CaptureTarget, ControllerNumber, ControllerSnapshot};
use crate::panel::PanelHost;
use crate::widgets::{row_button, section_title, stepper, tab_strip, tabbed_box};
use repose_core::{Modifier, PaddingValues, UnitExt, View};
use repose_ui::TextStyle;
use serde_json::Value;


pub trait ControllerHost: PanelHost {
    fn controllers(&self) -> &ControllerSnapshot;
    fn binds(&self) -> Option<&Value>;
    fn controller_capture(&self) -> Option<CaptureTarget>;
    fn controller_page(&self) -> usize;
    fn rumble_testing(&self, port: usize) -> bool;
    fn assign(&self, port: usize, choice: i64) -> Self::Action;
    fn capture(&self, target: CaptureTarget) -> Self::Action;
    fn adjust(&self, port: usize, number: ControllerNumber, delta: i32) -> Self::Action;
    fn rumble(&self, port: usize, on: bool) -> Self::Action;
    fn force_rumble(&self, port: usize, on: bool) -> Self::Action;
    fn deadzone(&self, port: usize, on: bool) -> Self::Action;
    fn reset(&self, port: usize) -> Self::Action;
    fn cancel_capture(&self) -> Self::Action;
    fn page(&self, page: usize) -> Self::Action;
    fn clear_port(&self, port: usize) -> Self::Action;
    fn led_toggle(&self, key: String, on: bool) -> Self::Action;
    fn led_enabled(&self, key: &str) -> bool;
    fn port_tab(&self, port: usize) -> Self::Action;
}

pub fn controller_view<H: ControllerHost>(data: &H, port: usize) -> View {
    use crate::controller::{AxisSnapshot, DeviceInfo};
    let port = port.min(3);
    let tabs = ["Port 1", "Port 2", "Port 3", "Port 4"].into_iter().enumerate()
        .map(|(port, title)| (title, data.port_tab(port))).collect();
    let strip = tab_strip(data, port, tabs);
    let snapshot = &data.controllers().ports[port];
    let device: Option<DeviceInfo> = snapshot.device.clone();
    let keyboard = snapshot.keyboard_active;
    let mut rows = vec![];
    rows.push(row_button("Cancel Binding".into(), "".into(), false, data, data.cancel_capture()));
    rows.push(section_title("Device"));
    let selected_device = device.as_ref().map(|device| device.id as i64);
    rows.push(row_button(
        "None".into(),
        if selected_device.is_none() && !keyboard { "Selected" } else { "" }.into(),
        false,
        data,
        data.assign(port, -2),
    ));
    rows.push(row_button(
        "Keyboard".into(),
        if keyboard { "Selected" } else { "" }.into(),
        false,
        data,
        data.assign(port, -1),
    ));
    for entry in &data.controllers().devices {
        rows.push(row_button(
            entry.name.clone(),
            if selected_device == Some(entry.id as i64) { "Selected" } else { "" }.into(),
            false,
            data,
            data.assign(port, entry.id as i64),
        ));
    }
    rows.push(section_title("Options"));
    let led_key = format!("game.enableLED_port{port}");
    let led = data.led_enabled(&led_key);
    rows.push(row_button(
        "Enable LED Status".into(),
        if led { "On" } else { "Off" }.into(),
        false,
        data,
        data.led_toggle(led_key, !led),
    ));
    let deadzones = snapshot.mapping.dead_zones.use_deadzones;
    rows.push(row_button(
        "Enable Dead Zones".into(),
        if deadzones { "On" } else { "Off" }.into(),
        device.is_none(),
        data,
        data.deadzone(port, !deadzones),
    ));
    rows.push(row_button(
        "Restore Controller Defaults".into(),
        "".into(),
        device.is_none(),
        data,
        data.reset(port),
    ));

    let page = data.controller_page().min(4);
    rows.push(section_title("Pages"));
    for (index, label) in ["Buttons", "Triggers", "Sticks", "Rumble", "Custom Action Bindings"].into_iter().enumerate() {
        rows.push(row_button(
            label.into(),
            if page == index { "Selected" } else { "" }.into(),
            false,
            data,
            data.page(index),
        ));
    }

    let capturing_target = data.controller_capture();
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
                rows.push(row_button(name.into(), value, false, data, data.capture(capture)));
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
                rows.push(row_button(name.into(), value, false, data, data.capture(capture)));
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
                rows.push(row_button(name.into(), value, false, data, data.capture(capture)));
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
                rows.push(row_button(name.into(), value, false, data, data.capture(capture)));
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
                            data.adjust(port, key, -5),
                            data.adjust(port, key, 5),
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
                        data.adjust(port, ControllerNumber::StickDeadzone, -5),
                        data.adjust(port, ControllerNumber::StickDeadzone, 5),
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
                        data.adjust(port, ControllerNumber::SubstickDeadzone, -5),
                        data.adjust(port, ControllerNumber::SubstickDeadzone, 5),
                    ));
                }
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        3 => {
            if device.is_some() {
                rows.push(section_title("Rumble"));
                let testing = data.rumble_testing(port);
                rows.push(row_button(
                    "Test Rumble".into(),
                    if testing { "Stop" } else { "Start" }.into(),
                    false,
                    data,
                    data.rumble(port, !testing),
                ));
                rows.push(row_button(
                    "Use Device Haptics".into(),
                    if snapshot.force_device_rumble { "On" } else { "Off" }.into(),
                    false,
                    data,
                    data.force_rumble(port, !snapshot.force_device_rumble),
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
                        data.adjust(port, key, -5),
                        data.adjust(port, key, 5),
                    ));
                }
            } else {
                rows.push(section_title("No Device Selected"));
            }
        }
        _ => {
            rows.push(section_title("Custom Action Bindings"));
            if let Some(binds) = data.binds().as_ref().and_then(|b| b.as_array()) {
                for (action_idx, action) in binds.iter().enumerate() {
                    let name = action.get("name").and_then(Value::as_str).unwrap_or("");
                    let value = action
                        .get("ports")
                        .and_then(|p| p.as_array())
                        .and_then(|ports| ports.get(port))
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    let is_capturing = data.controller_capture() == Some(CaptureTarget::Action(port, action_idx));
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
                        data.capture(CaptureTarget::Action(port, action_idx)),
                    ));
                }
            }
            rows.push(row_button("Clear Port".into(), "".into(), false, data, data.clear_port(port)));
        }
    }
    tabbed_box(data, strip, rows)
}
