use repose_core::input::{GamepadAxis, GamepadButton};
use repose_core::runtime::Scheduler;

use crate::abi::{
    BUTTON_A, BUTTON_B, BUTTON_DDOWN, BUTTON_DLEFT, BUTTON_DRIGHT, BUTTON_DUP, BUTTON_L, BUTTON_R,
    BUTTON_START, BUTTON_X, BUTTON_Y, BUTTON_Z, HostInput,
};

fn axis_i8(value: f32) -> i8 {
    (value.clamp(-1.0, 1.0) * 127.0).round() as i8
}

fn trigger_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn mouse_delta(value: f32) -> i16 {
    let value = value.round() as i32;
    value.clamp(i16::MIN as i32, i16::MAX as i32) as i16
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

    let touch = sched.touch_points.first().map(|&(_, x, y)| (x, y));
    match (sched.pointer_pos_px.or(touch), *pointer) {
        (Some(now), Some(before)) => {
            input.mouse_dx = mouse_delta(now.0 - before.0);
            input.mouse_dy = mouse_delta(now.1 - before.1);
            *pointer = Some(now);
        }
        (Some(now), None) => *pointer = Some(now),
        (None, _) => *pointer = None,
    }

    input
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
    let ly = axis_i8(-pad.axis(GamepadAxis::LeftStickY));
    let rx = axis_i8(pad.axis(GamepadAxis::RightStickX));
    let ry = axis_i8(-pad.axis(GamepadAxis::RightStickY));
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
