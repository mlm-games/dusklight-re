use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use console_input::bindings::*;
use console_input::PadStatus;
use repose_core::input::{GamepadAxis, GamepadButton, GamepadPad, PhysicalKey};
use repose_core::runtime::Scheduler;

static RUMBLE_TEST: Mutex<Option<(usize, web_time::Instant)>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: u32,
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    serial: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AxisSnapshot {
    pub native_axis: i32,
    pub sign: i32,
    pub native_button: i32,
}

#[derive(Clone, Debug)]
pub struct PortSnapshot {
    pub device: Option<DeviceInfo>,
    pub keyboard_active: bool,
    pub keyboard_buttons: [i32; PAD_BUTTON_COUNT],
    pub keyboard_axes: [i32; PAD_AXIS_COUNT],
    pub mapping: DeviceMapping,
    pub pad_buttons: [u32; PAD_BUTTON_COUNT],
    pub pad_axes: [AxisSnapshot; PAD_AXIS_COUNT],
    pub rumble_low: u16,
    pub rumble_high: u16,
    pub force_device_rumble: bool,
    pub gamecube: bool,
}

impl Default for PortSnapshot {
    fn default() -> Self {
        let mapping = DeviceMapping::for_device(0, 0, "");
        let pad_buttons = mapping.buttons.map(|entry| entry.native_button);
        let pad_axes = mapping.axes.map(|entry| AxisSnapshot {
            native_axis: entry.native_axis,
            sign: entry.sign,
            native_button: entry.native_button,
        });
        Self {
            device: None,
            keyboard_active: false,
            keyboard_buttons: [PAD_KEY_INVALID; PAD_BUTTON_COUNT],
            keyboard_axes: [PAD_KEY_INVALID; PAD_AXIS_COUNT],
            mapping,
            pad_buttons,
            pad_axes,
            rumble_low: 0x7fff,
            rumble_high: 0x7fff,
            force_device_rumble: false,
            gamecube: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ControllerSnapshot {
    pub devices: Vec<DeviceInfo>,
    pub ports: [PortSnapshot; 4],
}

pub struct Mapper {
    dir: Option<PathBuf>,
    keyboard: KeyboardBindings,
    prefs: PortPreferences,
    devices: Vec<DeviceInfo>,
    mappings: HashMap<String, DeviceMapping>,
    files: HashMap<String, PathBuf>,
    continuous_rumble: Option<(usize, f32)>,
    last_continuous_frame: u64,
    continuous_elapsed: u64,
    frame: u64,
    pulse_ms: u32,
}

impl Default for Mapper {
    fn default() -> Self {
        Self::new()
    }
}

fn device_key(device: &DeviceInfo) -> String {
    format!("{}:{}:{}", device.name, device.vendor, device.product)
}

fn suffix_for(vendor: u16, product: u16) -> String {
    format!("_{vendor:04X}_{product:04X}.controller")
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| std::io::Error::other("missing parent"))?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|err| err.error)?;
    Ok(())
}

fn mouse_pressed(sched: &Scheduler, scancode: i32) -> bool {
    match scancode {
        PAD_KEY_MOUSE_LEFT => sched.mouse_primary,
        PAD_KEY_MOUSE_MIDDLE => sched.mouse_middle,
        PAD_KEY_MOUSE_RIGHT => sched.mouse_secondary,
        _ => false,
    }
}

fn scancode_pressed(sched: &Scheduler, scancode: i32) -> bool {
    if scancode < 0 {
        return mouse_pressed(sched, scancode);
    }
    physical_from_scancode(scancode).is_some_and(|key| sched.held_keys.contains(&key))
}

pub fn physical_from_scancode(scancode: i32) -> Option<PhysicalKey> {
    use PhysicalKey::*;
    Some(match scancode {
        4 => KeyA,
        5 => KeyB,
        6 => KeyC,
        7 => KeyD,
        8 => KeyE,
        9 => KeyF,
        10 => KeyG,
        11 => KeyH,
        12 => KeyI,
        13 => KeyJ,
        14 => KeyK,
        15 => KeyL,
        16 => KeyM,
        17 => KeyN,
        18 => KeyO,
        19 => KeyP,
        20 => KeyQ,
        21 => KeyR,
        22 => KeyS,
        23 => KeyT,
        24 => KeyU,
        25 => KeyV,
        26 => KeyW,
        27 => KeyX,
        28 => KeyY,
        29 => KeyZ,
        30 => Digit1,
        31 => Digit2,
        32 => Digit3,
        33 => Digit4,
        34 => Digit5,
        35 => Digit6,
        36 => Digit7,
        37 => Digit8,
        38 => Digit9,
        39 => Digit0,
        40 => Enter,
        41 => Escape,
        42 => Backspace,
        43 => Tab,
        44 => Space,
        45 => Minus,
        46 => Equal,
        47 => BracketLeft,
        48 => BracketRight,
        49 => Backslash,
        51 => Semicolon,
        52 => Quote,
        53 => Backquote,
        54 => Comma,
        55 => Period,
        56 => Slash,
        57 => CapsLock,
        58 => F1,
        59 => F2,
        60 => F3,
        61 => F4,
        62 => F5,
        63 => F6,
        64 => F7,
        65 => F8,
        66 => F9,
        67 => F10,
        68 => F11,
        69 => F12,
        70 => PrintScreen,
        71 => ScrollLock,
        72 => Pause,
        73 => Insert,
        74 => Home,
        75 => PageUp,
        76 => Delete,
        77 => End,
        78 => PageDown,
        79 => ArrowRight,
        80 => ArrowLeft,
        81 => ArrowDown,
        82 => ArrowUp,
        83 => NumLock,
        84 => NumpadDivide,
        85 => NumpadMultiply,
        86 => NumpadSubtract,
        87 => NumpadAdd,
        88 => NumpadEnter,
        89 => Numpad1,
        90 => Numpad2,
        91 => Numpad3,
        92 => Numpad4,
        93 => Numpad5,
        94 => Numpad6,
        95 => Numpad7,
        96 => Numpad8,
        97 => Numpad9,
        98 => Numpad0,
        99 => NumpadDecimal,
        100 => IntlBackslash,
        101 => ContextMenu,
        135 => IntlRo,
        137 => IntlYen,
        224 => ControlLeft,
        225 => ShiftLeft,
        226 => AltLeft,
        227 => SuperLeft,
        228 => ControlRight,
        229 => ShiftRight,
        230 => AltRight,
        231 => SuperRight,
        _ => return None,
    })
}

pub fn scancode_from_physical(key: PhysicalKey) -> i32 {
    use PhysicalKey::*;
    match key {
        KeyA => 4,
        KeyB => 5,
        KeyC => 6,
        KeyD => 7,
        KeyE => 8,
        KeyF => 9,
        KeyG => 10,
        KeyH => 11,
        KeyI => 12,
        KeyJ => 13,
        KeyK => 14,
        KeyL => 15,
        KeyM => 16,
        KeyN => 17,
        KeyO => 18,
        KeyP => 19,
        KeyQ => 20,
        KeyR => 21,
        KeyS => 22,
        KeyT => 23,
        KeyU => 24,
        KeyV => 25,
        KeyW => 26,
        KeyX => 27,
        KeyY => 28,
        KeyZ => 29,
        Digit1 => 30,
        Digit2 => 31,
        Digit3 => 32,
        Digit4 => 33,
        Digit5 => 34,
        Digit6 => 35,
        Digit7 => 36,
        Digit8 => 37,
        Digit9 => 38,
        Digit0 => 39,
        Enter => 40,
        Escape => 41,
        Backspace => 42,
        Tab => 43,
        Space => 44,
        Minus => 45,
        Equal => 46,
        BracketLeft => 47,
        BracketRight => 48,
        Backslash => 49,
        Semicolon => 51,
        Quote => 52,
        Backquote => 53,
        Comma => 54,
        Period => 55,
        Slash => 56,
        CapsLock => 57,
        F1 => 58,
        F2 => 59,
        F3 => 60,
        F4 => 61,
        F5 => 62,
        F6 => 63,
        F7 => 64,
        F8 => 65,
        F9 => 66,
        F10 => 67,
        F11 => 68,
        F12 => 69,
        PrintScreen => 70,
        ScrollLock => 71,
        Pause => 72,
        Insert => 73,
        Home => 74,
        PageUp => 75,
        Delete => 76,
        End => 77,
        PageDown => 78,
        ArrowRight => 79,
        ArrowLeft => 80,
        ArrowDown => 81,
        ArrowUp => 82,
        NumLock => 83,
        NumpadDivide => 84,
        NumpadMultiply => 85,
        NumpadSubtract => 86,
        NumpadAdd => 87,
        NumpadEnter => 88,
        Numpad1 => 89,
        Numpad2 => 90,
        Numpad3 => 91,
        Numpad4 => 92,
        Numpad5 => 93,
        Numpad6 => 94,
        Numpad7 => 95,
        Numpad8 => 96,
        Numpad9 => 97,
        Numpad0 => 98,
        NumpadDecimal => 99,
        IntlBackslash => 100,
        ContextMenu => 101,
        IntlRo => 135,
        IntlYen => 137,
        ControlLeft => 224,
        ShiftLeft => 225,
        AltLeft => 226,
        SuperLeft => 227,
        ControlRight => 228,
        ShiftRight => 229,
        AltRight => 230,
        SuperRight => 231,
        Unidentified => PAD_KEY_INVALID,
    }
}

pub fn sdl_button_for_repose(button: GamepadButton) -> Option<u32> {
    Some(match button {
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
    })
}

pub fn repose_button_for_sdl(id: i64) -> Option<GamepadButton> {
    Some(match id {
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
        _ => return None,
    })
}

fn native_pad_state(pad: &GamepadPad) -> NativePadState {
    let mut buttons = 0u32;
    for &button in &pad.pressed {
        if let Some(id) = sdl_button_for_repose(button) {
            buttons |= 1 << id;
        }
    }
    let axes = [
        pad.axis(GamepadAxis::LeftStickX),
        -pad.axis(GamepadAxis::LeftStickY),
        pad.axis(GamepadAxis::RightStickX),
        -pad.axis(GamepadAxis::RightStickY),
        pad.axis(GamepadAxis::LeftTrigger),
        pad.axis(GamepadAxis::RightTrigger),
    ];
    NativePadState { buttons, axes }
}

impl Mapper {
    pub fn new() -> Self {
        let dir = crate::preferences::directory();
        let mut mapper = Self {
            dir,
            keyboard: KeyboardBindings::default(),
            prefs: PortPreferences::default(),
            devices: Vec::new(),
            mappings: HashMap::new(),
            files: HashMap::new(),
            continuous_rumble: None,
            last_continuous_frame: 0,
            continuous_elapsed: 0,
            frame: 0,
            pulse_ms: 30,
        };
        mapper.reload();
        mapper
    }

    pub fn reload(&mut self) {
        self.dir = crate::preferences::directory();
        self.mappings.clear();
        self.files.clear();
        let Some(dir) = &self.dir else {
            self.keyboard = KeyboardBindings::default();
            self.prefs = PortPreferences::default();
            return;
        };
        self.keyboard = fs::read(dir.join("keyboard_bindings.dat"))
            .ok()
            .and_then(|bytes| parse_keyboard_bindings(&bytes))
            .unwrap_or_default();
        self.prefs = fs::read(dir.join("controller_ports.dat"))
            .ok()
            .and_then(|bytes| parse_port_preferences(&bytes))
            .unwrap_or_default();
    }

    pub fn set_devices(&mut self, pads: &[GamepadPad]) {
        if self.devices.len() == pads.len() && self.devices.iter().zip(pads).all(|(device, pad)| {
            device.id == pad.id && device.name == pad.name
                && device.vendor == pad.vendor_id && device.product == pad.product_id
        }) {
            return;
        }
        self.devices = pads
            .iter()
            .map(|pad| DeviceInfo {
                id: pad.id,
                name: pad.name.clone(),
                vendor: pad.vendor_id,
                product: pad.product_id,
                #[cfg(target_os = "android")]
                serial: console_host::android::descriptor(pad.id).unwrap_or_else(|| pad.name.clone()),
                #[cfg(not(target_os = "android"))]
                serial: pad.name.clone(),
            })
            .collect();
    }

    fn device_file(&self, device: &DeviceInfo) -> Option<(String, PathBuf)> {
        let dir = self.dir.as_ref()?;
        let key = device_key(device);
        if let Some(path) = self.files.get(&key) {
            return Some((key, path.clone()));
        }
        let exact = dir.join(device_file_name(&device.name, device.vendor, device.product));
        let path = if exact.is_file() {
            exact
        } else {
            let suffix = suffix_for(device.vendor, device.product);
            let found = fs::read_dir(dir).ok().and_then(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .find(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.ends_with(&suffix))
                    })
            });
            found.unwrap_or(exact)
        };
        Some((key, path))
    }

    fn mapping_for(&mut self, device: &DeviceInfo) -> DeviceMapping {
        let key = device_key(device);
        if let Some(mapping) = self.mappings.get(&key) {
            return mapping.clone();
        }
        let located = self.device_file(device);
        let mapping = located
            .and_then(|(_, path)| {
                self.files.insert(key.clone(), path.clone());
                fs::read(path).ok().and_then(|bytes| parse_device_mapping(&bytes, 0))
            })
            .unwrap_or_else(|| DeviceMapping::for_device(device.vendor, device.product, &device.name));
        self.mappings.insert(key, mapping.clone());
        mapping
    }

    fn resolve_ports(&self) -> [Option<usize>; 4] {
        let mut result = [None; 4];
        let any_configured = self.prefs.ports.iter().any(|port| port.state != PORT_UNSET);
        if !any_configured {
            for (port, slot) in result.iter_mut().enumerate() {
                if port < self.devices.len() {
                    *slot = Some(port);
                }
            }
            return result;
        }
        let mut claimed = vec![false; self.devices.len()];
        for pass in 0..3 {
            for port in 0..4 {
                if result[port].is_some() {
                    continue;
                }
                let pref = &self.prefs.ports[port];
                if pref.state != PORT_CONTROLLER {
                    continue;
                }
                let identity = guid_vendor_product(&pref.guid);
                let serial = normalize_serial(&pref.serial);
                for (index, device) in self.devices.iter().enumerate() {
                    if claimed[index] {
                        continue;
                    }
                    let vendor_product_match = identity.is_some_and(|(vendor, product)| {
                        vendor == device.vendor && product == device.product && (vendor != 0 || product != 0)
                    });
                    let name_match = !serial.is_empty() && (serial == normalize_serial(&device.serial)
                        || serial == normalize_serial(&device.name));
                    let matches = match pass {
                        0 => name_match && identity == Some((device.vendor, device.product)),
                        1 => vendor_product_match,
                        _ => name_match || identity.is_some_and(|(vendor, product)| vendor == 0 && product == 0),
                    };
                    if matches {
                        result[port] = Some(index);
                        claimed[index] = true;
                        break;
                    }
                }
            }
        }
        result
    }

    fn keyboard_status(&self, port: usize, sched: &Scheduler) -> Option<PadStatus> {
        let keyboard = &self.keyboard.ports[port];
        if !keyboard.active {
            return None;
        }
        Some(map_keyboard(keyboard, |scancode| scancode_pressed(sched, scancode)))
    }

    pub fn evaluate(&mut self, sched: &Scheduler) -> [Option<PadStatus>; 4] {
        let resolved = self.resolve_ports();
        std::array::from_fn(|port| {
            let keyboard = self.keyboard_status(port, sched);
            let pad = resolved[port].map(|index| {
                let mapping = self.mapping_for(&self.devices[index].clone());
                map_gamepad(&mapping, &native_pad_state(&sched.gamepads[index]))
            });
            match (keyboard, pad) {
                (Some(mut keyboard), Some(pad)) => {
                    converge(&mut keyboard, &pad);
                    Some(keyboard)
                }
                (Some(keyboard), None) => Some(keyboard),
                (None, Some(pad)) => Some(pad),
                (None, None) => None,
            }
        })
    }

    pub fn action_pressed(&self, port: usize, binding: i64, sched: &Scheduler) -> bool {
        let keyboard_active = self.keyboard.ports.get(port).is_some_and(|port| port.active);
        if keyboard_active {
            let valid = (PAD_KEY_MOUSE_X2 as i64..=-2).contains(&binding) || binding >= 4;
            return valid && scancode_pressed(sched, binding as i32);
        }
        if binding < 0 {
            return false;
        }
        let resolved = self.resolve_ports();
        let Some(Some(index)) = resolved.get(port) else { return false };
        let device = &self.devices[*index];
        let Some(pad) = sched.gamepads.iter().find(|pad| pad.id == device.id) else { return false };
        repose_button_for_sdl(binding).is_some_and(|button| pad.button(button))
    }

    pub fn action_bound(&self, port: usize, binding: i64) -> bool {
        let keyboard_active = self.keyboard.ports.get(port).is_some_and(|port| port.active);
        if keyboard_active {
            return (PAD_KEY_MOUSE_X2 as i64..=-2).contains(&binding) || binding >= 4;
        }
        binding >= 0
    }

    pub fn device_for_port(&self, port: usize) -> Option<DeviceInfo> {
        let resolved = self.resolve_ports();
        let index = (*resolved.get(port)?)?;
        self.devices.get(index).cloned()
    }

    pub fn keyboard_active(&self, port: usize) -> bool {
        self.keyboard.ports.get(port).is_some_and(|port| port.active)
    }

    pub fn set_keyboard_button(&mut self, port: usize, pad_button: u16, scancode: i32) -> bool {
        if port >= 4 {
            return false;
        }
        self.keyboard.ports[port].set_button(pad_button, scancode);
        self.save_keyboard()
    }

    pub fn set_keyboard_axis(&mut self, port: usize, pad_axis: u16, scancode: i32) -> bool {
        if port >= 4 {
            return false;
        }
        self.keyboard.ports[port].set_axis(pad_axis, scancode);
        self.save_keyboard()
    }

    pub fn clear_device_mapping(&mut self, port: usize) -> bool {
        let resolved = self.resolve_ports();
        let Some(Some(index)) = resolved.get(port) else { return false };
        let device = self.devices[*index].clone();
        let default = DeviceMapping::for_device(device.vendor, device.product, &device.name);
        self.store_mapping(&device, &default)
    }

    pub fn update_device_mapping(
        &mut self,
        port: usize,
        update: impl FnOnce(&mut DeviceMapping),
    ) -> bool {
        let resolved = self.resolve_ports();
        let Some(Some(index)) = resolved.get(port) else { return false };
        let device = self.devices[*index].clone();
        let mut mapping = self.mapping_for(&device);
        update(&mut mapping);
        self.store_mapping(&device, &mapping)
    }

    fn store_mapping(&mut self, device: &DeviceInfo, mapping: &DeviceMapping) -> bool {
        let Some((key, path)) = self.device_file(device) else { return false };
        let existing = fs::read(&path).ok();
        let gamecube = device.vendor == 0x057e && device.product == 0x0337;
        let bytes = encode_device_mapping(existing.as_deref(), mapping, gamecube, 0);
        if atomic_write(&path, &bytes).is_err() {
            return false;
        }
        self.files.insert(key.clone(), path);
        self.mappings.insert(key, mapping.clone());
        true
    }

    fn save_keyboard(&mut self) -> bool {
        let Some(dir) = &self.dir else { return false };
        let bytes = encode_keyboard_bindings(&self.keyboard);
        atomic_write(&dir.join("keyboard_bindings.dat"), &bytes).is_ok()
    }

    fn save_prefs(&mut self) -> bool {
        let Some(dir) = &self.dir else { return false };
        let bytes = encode_port_preferences(&self.prefs);
        atomic_write(&dir.join("controller_ports.dat"), &bytes).is_ok()
    }

    pub fn assign(&mut self, port: usize, choice: i64) -> bool {
        if port >= 4 {
            return false;
        }
        match choice {
            -2 => {
                self.prefs.ports[port] = PortPreference { state: PORT_NONE, ..Default::default() };
                self.keyboard.ports[port].active = false;
            }
            -1 => {
                self.prefs.ports[port] = PortPreference { state: PORT_NONE, ..Default::default() };
                self.keyboard.ports[port].active = true;
            }
            id => {
                let device = self
                    .devices
                    .iter()
                    .find(|device| device.id == id as u32)
                    .cloned();
                let Some(device) = device else { return false };
                for (other, slot) in self.resolve_ports().into_iter().enumerate() {
                    if other != port && slot.is_some_and(|i| self.devices[i].id == device.id) {
                        self.prefs.ports[other] = PortPreference { state: PORT_NONE, ..Default::default() };
                    }
                }
                self.prefs.ports[port] = PortPreference {
                    state: PORT_CONTROLLER,
                    guid: synthetic_guid(device.vendor, device.product),
                    serial: device.serial,
                };
                self.keyboard.ports[port].active = false;
            }
        }
        let prefs = self.save_prefs();
        let keyboard = self.save_keyboard();
        prefs && keyboard
    }

    pub fn rumble(&mut self, port: usize, low: u16, high: u16, duration: u32) {
        let device = self.device_for_port(port);
        if duration == u32::MAX && low | high != 0 {
            #[cfg(feature = "real-core")]
            let fps = crate::game_api::preferred_frame_rate();
            #[cfg(not(feature = "real-core"))]
            let fps = 60.0f32;
            let pulse = fps.round().clamp(1., 120.) as u32 + 30;
            self.pulse_ms = pulse;
            let amplitude = low.max(high) as f32 / 65535.;
            let pulsing = self.continuous_rumble
                .filter(|(other, _)| *other == port)
                .is_none_or(|(_, value)| (value - amplitude).abs() > 0.02);
            if pulsing {
                let mapping = device.as_ref().map(|device| self.mapping_for(device));
                self.deliver(port, device, mapping, low, high, pulse);
            }
            self.continuous_rumble = Some((port, amplitude));
            self.last_continuous_frame = self.continuous_elapsed;
            return;
        }
        if low | high == 0 && self.continuous_rumble.is_some_and(|(other, _)| other == port) {
            self.continuous_rumble = None;
        }
        let mapping = device.as_ref().map(|device| self.mapping_for(device));
        self.deliver(port, device, mapping, low, high, duration);
    }

    fn deliver(&mut self, port: usize, device: Option<DeviceInfo>, mapping: Option<DeviceMapping>, low: u16, high: u16, duration: u32) {
        let low = low as f32 / 65535.;
        let high = high as f32 / 65535.;
        #[cfg(target_os = "android")]
        {
            if let Some(device) = device
                && !mapping.is_some_and(|mapping| mapping.force_device_rumble)
                && rumble_controller(device.id, low, high, duration)
            {
                return;
            }
            if duration == 0 { rlobkit_app_events::vibrator::stop(); }
            else { rlobkit_app_events::vibrator::rumble(low, high, duration); }
        }
        #[cfg(not(target_os = "android"))]
        repose_core::rumble::push(low, high, duration);
    }

    pub fn advance(&mut self, elapsed_ms: u32) {
        self.frame += 1;
        self.continuous_elapsed += elapsed_ms as u64;
        let Some((port, amplitude)) = self.continuous_rumble else {
            self.last_continuous_frame = self.continuous_elapsed;
            return;
        };
        if elapsed_ms == 0 { return; }
        if self.continuous_elapsed - self.last_continuous_frame >= self.pulse_ms as u64 {
            self.last_continuous_frame = self.continuous_elapsed;
            let value = (amplitude * 65535.) as u16;
            let device = self.device_for_port(port);
            let mapping = device.as_ref().map(|device| self.mapping_for(device));
            let low_high = mapping.as_ref().map_or((value, value), |m| (m.rumble_low, m.rumble_high));
            self.deliver(port, device, mapping, low_high.0, low_high.1, self.pulse_ms);
        }
    }

    pub fn test_rumble(&mut self, port: usize, on: bool) {
        *RUMBLE_TEST.lock().unwrap() = on.then(|| (port, web_time::Instant::now()));
        self.rumble(port, u16::MAX, u16::MAX, if on { 600 } else { 0 });
    }

    pub fn rumble_testing() -> Option<usize> {
        RUMBLE_TEST.lock().unwrap().as_ref()
            .filter(|(_, start)| start.elapsed().as_millis() < 600).map(|(port, _)| *port)
    }

    pub fn snapshot(&mut self) -> ControllerSnapshot {
        let resolved = self.resolve_ports();
        let mut ports: [PortSnapshot; 4] = std::array::from_fn(|_| PortSnapshot::default());
        for port in 0..4 {
            let keyboard = &self.keyboard.ports[port];
            let snapshot = &mut ports[port];
            snapshot.keyboard_active = keyboard.active;
            snapshot.keyboard_buttons = std::array::from_fn(|index| {
                keyboard.button_scancode(BUTTON_ORDER[index])
            });
            snapshot.keyboard_axes = std::array::from_fn(|index| {
                keyboard.axis_scancode(AXIS_ORDER[index])
            });
            if let Some(Some(index)) = resolved.get(port) {
                let device = self.devices[*index].clone();
                let mapping = self.mapping_for(&device);
                snapshot.gamecube = mapping.is_gamecube(device.vendor, device.product);
                snapshot.pad_buttons = mapping.buttons.map(|entry| entry.native_button);
                snapshot.pad_axes = mapping.axes.map(|entry| AxisSnapshot {
                    native_axis: entry.native_axis,
                    sign: entry.sign,
                    native_button: entry.native_button,
                });
                snapshot.rumble_low = mapping.rumble_low;
                snapshot.rumble_high = mapping.rumble_high;
                snapshot.force_device_rumble = mapping.force_device_rumble;
                snapshot.mapping = mapping;
                snapshot.device = Some(device);
            }
        }
        ControllerSnapshot { devices: self.devices.clone(), ports }
    }
}

fn converge(target: &mut PadStatus, other: &PadStatus) {
    console_input::merge_virtual_status(target, other);
}



#[cfg(target_os = "android")]
fn rumble_controller(id: u32, low: f32, high: f32, duration: u32) -> bool {
    use jni::objects::{JObject, JValue};
    let context = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        let activity = unsafe { JObject::from_raw(env, context.context().cast()) };
        let amplitude = ((low * 0.6 + high * 0.4) * 255.).round() as i32;
        env.call_method(&activity, jni::jni_str!("rumbleController"), jni::jni_sig!("(III)Z"),
            &[JValue::Int(id as i32), JValue::Int(amplitude), JValue::Int(duration as i32)])?.z()
    }).unwrap_or(false)
}
