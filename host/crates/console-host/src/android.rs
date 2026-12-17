use repose_core::input::{GamepadAxis as Axis, GamepadButton as Button, GamepadPad};
use std::collections::BTreeMap;
use std::sync::Mutex;
use winit::platform::android::activity::{
    InputStatus,
    input::{Axis as Raw, InputEvent, KeyAction, Keycode, MotionAction, Source},
};

#[derive(Default)]
struct Controller {
    pad: GamepadPad,
    descriptor: String,
    hat: [f32; 2],
    triggers: [bool; 2],
    use_rx_ry: bool,
    analog: [bool; 2],
}

static DEVICES: Mutex<BTreeMap<i32, Controller>> = Mutex::new(BTreeMap::new());

pub fn connect(id: i32, name: String, descriptor: String, vendor: u16, product: u16, axes: i32) {
    let pad = GamepadPad {
        id: id as u32,
        name,
        vendor_id: vendor,
        product_id: product,
        ..Default::default()
    };
    DEVICES.lock().unwrap().insert(id, Controller {
        pad,
        descriptor,
        use_rx_ry: axes & 1 != 0,
        analog: [axes & 2 != 0, axes & 4 != 0],
        ..Default::default()
    });
}

pub fn disconnect(id: i32) {
    DEVICES.lock().unwrap().remove(&id);
}

pub fn clear() {
    DEVICES.lock().unwrap().clear();
}

pub fn descriptor(id: u32) -> Option<String> {
    DEVICES.lock().unwrap().get(&(id as i32)).map(|d| d.descriptor.clone())
}

pub fn snapshot(pads: &mut Vec<GamepadPad>) {
    pads.clear();
    for device in DEVICES.lock().unwrap().values() {
        let mut pad = device.pad.clone();
        let [x, y] = device.hat;
        for (value, button) in [
            (-x, Button::DPadLeft), (x, Button::DPadRight),
            (-y, Button::DPadUp), (y, Button::DPadDown),
        ] {
            if value > 0.5 { pad.pressed.insert(button); }
        }
        for (i, trigger) in [Axis::LeftTrigger, Axis::RightTrigger].into_iter().enumerate() {
            if !device.analog[i] && device.triggers[i] {
                pad.axes.insert(trigger, 1.);
            }
        }
        pads.push(pad);
    }
}

pub fn filter(event: &InputEvent<'_>) -> Option<InputStatus> {
    match event {
        InputEvent::MotionEvent(event) if matches!(event.source(), Source::Joystick | Source::Gamepad) => {
            let mut devices = DEVICES.lock().unwrap();
            if let Some(device) = devices.get_mut(&event.device_id()) {
                if event.action() == MotionAction::Cancel || event.pointer_count() == 0 {
                    device.pad.axes.clear();
                    device.hat = [0.; 2];
                    device.triggers = [false; 2];
                } else {
                    let pointer = event.pointer_at_index(0);
                    let read = |axis| pointer.axis_value(axis).clamp(-1., 1.);
                    let (rx, ry) = if device.use_rx_ry { (Raw::Rx, Raw::Ry) } else { (Raw::Z, Raw::Rz) };
                    device.pad.axes.extend([
                        (Axis::LeftStickX, read(Raw::X)),
                        (Axis::LeftStickY, -read(Raw::Y)),
                        (Axis::RightStickX, read(rx)),
                        (Axis::RightStickY, -read(ry)),
                        (Axis::LeftTrigger, read(Raw::Ltrigger).max(read(Raw::Brake)).max(0.)),
                        (Axis::RightTrigger, read(Raw::Rtrigger).max(read(Raw::Gas)).max(0.)),
                    ]);
                    device.hat = [read(Raw::HatX), read(Raw::HatY)];
                }
            }
        }
        InputEvent::KeyEvent(event) => {
            let mut devices = DEVICES.lock().unwrap();
            let device = devices.get_mut(&event.device_id())?;
            let pressed = event.action() == KeyAction::Down;
            match event.key_code() {
                Keycode::ButtonL2 => device.triggers[0] = pressed,
                Keycode::ButtonR2 => device.triggers[1] = pressed,
                code => {
                    let button = repose_platform::gamepad::android_code_to_button(code.into())?;
                    if pressed { device.pad.pressed.insert(button); } else { device.pad.pressed.remove(&button); }
                }
            }
        }
        _ => return None,
    }
    repose_core::request_frame();
    Some(InputStatus::Handled)
}
