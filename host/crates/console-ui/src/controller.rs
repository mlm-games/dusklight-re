use console_input::bindings::{DeviceMapping, PAD_AXIS_COUNT, PAD_BUTTON_COUNT, PAD_KEY_INVALID};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: u32,
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    pub serial: String,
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
