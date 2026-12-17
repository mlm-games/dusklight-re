use repose_core::input::{GamepadAxis, GamepadButton};
use repose_core::runtime::Scheduler;

use crate::abi::{
    BUTTON_A, BUTTON_B, BUTTON_DDOWN, BUTTON_DLEFT, BUTTON_DRIGHT, BUTTON_DUP, BUTTON_L, BUTTON_R,
    BUTTON_START, BUTTON_X, BUTTON_Y, BUTTON_Z, HostInput,
};

fn axis_i8(value: f32) -> i8 {
    console_input::axis_f32_to_i8(value)
}

fn trigger_u8(value: f32) -> u8 {
    console_input::trigger_f32_to_u8(value)
}

pub fn host_to_pad(input: &HostInput) -> console_input::PadStatus {
    let mut pad = console_input::PadStatus {
        ext_button: input.ext_button,
        analog_a: input.analog_a,
        analog_b: input.analog_b,
        stick_x: input.stick_x,
        stick_y: input.stick_y,
        substick_x: input.cstick_x,
        substick_y: input.cstick_y,
        trigger_left: input.trigger_l,
        trigger_right: input.trigger_r,
        ..console_input::PadStatus::default()
    };
    if input.buttons & BUTTON_A != 0 {
        pad.button |= console_input::BUTTON_A;
    }
    if input.buttons & BUTTON_B != 0 {
        pad.button |= console_input::BUTTON_B;
    }
    if input.buttons & BUTTON_X != 0 {
        pad.button |= console_input::BUTTON_X;
    }
    if input.buttons & BUTTON_Y != 0 {
        pad.button |= console_input::BUTTON_Y;
    }
    if input.buttons & BUTTON_START != 0 {
        pad.button |= console_input::BUTTON_START;
    }
    if input.buttons & BUTTON_Z != 0 {
        pad.button |= console_input::TRIGGER_Z;
    }
    if input.buttons & BUTTON_L != 0 {
        pad.button |= console_input::TRIGGER_L;
    }
    if input.buttons & BUTTON_R != 0 {
        pad.button |= console_input::TRIGGER_R;
    }
    if input.buttons & BUTTON_DUP != 0 {
        pad.button |= console_input::BUTTON_UP;
    }
    if input.buttons & BUTTON_DDOWN != 0 {
        pad.button |= console_input::BUTTON_DOWN;
    }
    if input.buttons & BUTTON_DLEFT != 0 {
        pad.button |= console_input::BUTTON_LEFT;
    }
    if input.buttons & BUTTON_DRIGHT != 0 {
        pad.button |= console_input::BUTTON_RIGHT;
    }
    pad
}

fn apply_pad_to_host(pad: &console_input::PadStatus, input: &mut HostInput) {
    input.ext_button = pad.ext_button;
    input.analog_a = pad.analog_a;
    input.analog_b = pad.analog_b;
    if pad.button & console_input::BUTTON_A != 0 {
        input.buttons |= BUTTON_A;
    }
    if pad.button & console_input::BUTTON_B != 0 {
        input.buttons |= BUTTON_B;
    }
    if pad.button & console_input::BUTTON_X != 0 {
        input.buttons |= BUTTON_X;
    }
    if pad.button & console_input::BUTTON_Y != 0 {
        input.buttons |= BUTTON_Y;
    }
    if pad.button & console_input::BUTTON_START != 0 {
        input.buttons |= BUTTON_START;
    }
    if pad.button & console_input::TRIGGER_Z != 0 {
        input.buttons |= BUTTON_Z;
    }
    if pad.button & console_input::TRIGGER_L != 0 {
        input.buttons |= BUTTON_L;
    }
    if pad.button & console_input::TRIGGER_R != 0 {
        input.buttons |= BUTTON_R;
    }
    if pad.button & console_input::BUTTON_UP != 0 {
        input.buttons |= BUTTON_DUP;
    }
    if pad.button & console_input::BUTTON_DOWN != 0 {
        input.buttons |= BUTTON_DDOWN;
    }
    if pad.button & console_input::BUTTON_LEFT != 0 {
        input.buttons |= BUTTON_DLEFT;
    }
    if pad.button & console_input::BUTTON_RIGHT != 0 {
        input.buttons |= BUTTON_DRIGHT;
    }
    input.stick_x = pad.stick_x;
    input.stick_y = pad.stick_y;
    input.cstick_x = pad.substick_x;
    input.cstick_y = pad.substick_y;
    input.trigger_l = pad.trigger_left;
    input.trigger_r = pad.trigger_right;
}

pub fn merge_touch(input: &mut HostInput, touch: &console_input::PadStatus) {
    let mut pad = host_to_pad(input);
    console_input::merge_virtual_status(&mut pad, touch);
    apply_pad_to_host(&pad, input);
}

fn mouse_delta(value: f32) -> i16 {
    let value = value.round() as i32;
    value.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

pub fn sample_pad(
    sched: &Scheduler,
    pointer: &mut Option<(f32, f32)>,
    force_focus: bool,
    pad: Option<&console_input::PadStatus>,
) -> HostInput {
    if !sched.window_focused && !force_focus {
        *pointer = None;
        return HostInput::default();
    }

    let mut input = HostInput {
        focused: 1,
        ..HostInput::default()
    };
    if let Some(pad) = pad {
        apply_pad_to_host(pad, &mut input);
    }
    update_mouse(sched, pointer, &mut input);
    input
}

pub fn sample(
    sched: &Scheduler,
    pointer: &mut Option<(f32, f32)>,
    force_focus: bool,
) -> HostInput {
    if !sched.window_focused && !force_focus {
        *pointer = None;
        return HostInput::default();
    }

    let mut input = HostInput {
        focused: 1,
        ..HostInput::default()
    };

    if let Some(pad) = sched.gamepads.first() {
        set_pad(&mut input, pad);
    }
    update_mouse(sched, pointer, &mut input);
    input
}

fn update_mouse(sched: &Scheduler, pointer: &mut Option<(f32, f32)>, input: &mut HostInput) {
    match (sched.pointer_pos_px, *pointer) {
        (Some(now), Some(before)) => {
            input.mouse_dx = mouse_delta(now.0 - before.0);
            input.mouse_dy = mouse_delta(now.1 - before.1);
            *pointer = Some(now);
        }
        (Some(now), None) => *pointer = Some(now),
        (None, _) => *pointer = None,
    }
}

pub fn apply_injected_pad(input: &mut HostInput, pad: &std::collections::HashSet<GamepadButton>) {
    let mut set = |bit: u32, button: GamepadButton| {
        if pad.contains(&button) {
            input.buttons |= bit;
        }
    };
    set(BUTTON_A, GamepadButton::South);
    set(BUTTON_B, GamepadButton::East);
    set(BUTTON_X, GamepadButton::West);
    set(BUTTON_Y, GamepadButton::North);
    set(BUTTON_Z, GamepadButton::RightShoulder);
    set(BUTTON_START, GamepadButton::Start);
    set(BUTTON_DUP, GamepadButton::DPadUp);
    set(BUTTON_DDOWN, GamepadButton::DPadDown);
    set(BUTTON_DLEFT, GamepadButton::DPadLeft);
    set(BUTTON_DRIGHT, GamepadButton::DPadRight);

}

fn set_pad(input: &mut HostInput, pad: &repose_core::input::GamepadPad) {
    let mut set = |bit: u32, button: GamepadButton| {
        if pad.button(button) {
            input.buttons |= bit;
        }
    };
    set(BUTTON_A, GamepadButton::South);
    set(BUTTON_B, GamepadButton::East);
    set(BUTTON_X, GamepadButton::West);
    set(BUTTON_Y, GamepadButton::North);
    set(BUTTON_Z, GamepadButton::RightShoulder);
    set(BUTTON_START, GamepadButton::Start);
    set(BUTTON_DUP, GamepadButton::DPadUp);
    set(BUTTON_DDOWN, GamepadButton::DPadDown);
    set(BUTTON_DLEFT, GamepadButton::DPadLeft);
    set(BUTTON_DRIGHT, GamepadButton::DPadRight);

    let lx = axis_i8(pad.axis(GamepadAxis::LeftStickX));
    let ly = axis_i8(pad.axis(GamepadAxis::LeftStickY));
    let rx = axis_i8(pad.axis(GamepadAxis::RightStickX));
    let ry = axis_i8(pad.axis(GamepadAxis::RightStickY));
    if lx.abs() > input.stick_x.abs() {
        input.stick_x = lx;
    }
    if ly.abs() > input.stick_y.abs() {
        input.stick_y = ly;
    }
    if rx.abs() > input.cstick_x.abs() {
        input.cstick_x = rx;
    }
    if ry.abs() > input.cstick_y.abs() {
        input.cstick_y = ry;
    }
    let lt = trigger_u8(pad.axis(GamepadAxis::LeftTrigger));
    let rt = trigger_u8(pad.axis(GamepadAxis::RightTrigger));
    input.trigger_l = lt;
    input.trigger_r = rt;
    if input.trigger_l > 0 {
        input.buttons |= BUTTON_L;
    }
    if input.trigger_r > 0 {
        input.buttons |= BUTTON_R;
    }
}
