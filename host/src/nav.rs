use std::collections::HashSet;

use repose_core::input::{GamepadAxis, GamepadButton, GamepadPad, PhysicalKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavAction {
    Focus(i8),
    Confirm,
    Back,
    Menu,
}

pub fn keyboard_actions(
    held: &HashSet<PhysicalKey>,
    prev: &HashSet<PhysicalKey>,
) -> Vec<NavAction> {
    let pressed = |key| held.contains(&key) && !prev.contains(&key);
    let mut actions = Vec::new();
    if pressed(PhysicalKey::ArrowDown) || pressed(PhysicalKey::PageDown) {
        actions.push(NavAction::Focus(1));
    }
    if pressed(PhysicalKey::ArrowUp) || pressed(PhysicalKey::PageUp) {
        actions.push(NavAction::Focus(-1));
    }
    if pressed(PhysicalKey::ArrowRight) {
        actions.push(NavAction::Focus(1));
    }
    if pressed(PhysicalKey::ArrowLeft) {
        actions.push(NavAction::Focus(-1));
    }
    if pressed(PhysicalKey::Enter)
        || pressed(PhysicalKey::NumpadEnter)
        || pressed(PhysicalKey::Space)
    {
        actions.push(NavAction::Confirm);
    }
    if pressed(PhysicalKey::Escape) {
        actions.push(NavAction::Back);
    }
    if pressed(PhysicalKey::F1) {
        actions.push(NavAction::Menu);
    }
    actions
}

pub fn held_key_focus(held: &HashSet<PhysicalKey>) -> Vec<i8> {
    let mut steps = Vec::new();
    if held.contains(&PhysicalKey::ArrowDown) || held.contains(&PhysicalKey::PageDown) {
        steps.push(1);
    }
    if held.contains(&PhysicalKey::ArrowUp) || held.contains(&PhysicalKey::PageUp) {
        steps.push(-1);
    }
    if held.contains(&PhysicalKey::ArrowRight) {
        steps.push(1);
    }
    if held.contains(&PhysicalKey::ArrowLeft) {
        steps.push(-1);
    }
    steps
}

pub fn held_pad_focus(pad: Option<&GamepadPad>) -> Vec<i8> {
    let Some(pad) = pad else {
        return Vec::new();
    };
    let mut steps = Vec::new();
    if pad.button(GamepadButton::DPadDown) || pad.button(GamepadButton::RightShoulder) {
        steps.push(1);
    }
    if pad.button(GamepadButton::DPadUp) || pad.button(GamepadButton::LeftShoulder) {
        steps.push(-1);
    }
    if pad.button(GamepadButton::DPadRight) {
        steps.push(1);
    }
    if pad.button(GamepadButton::DPadLeft) {
        steps.push(-1);
    }
    let x = pad.axis(GamepadAxis::LeftStickX);
    let y = pad.axis(GamepadAxis::LeftStickY);
    let direction = if y.abs() >= x.abs() {
        axis_direction(y)
    } else {
        axis_direction(x)
    };
    if direction != 0 {
        steps.push(direction);
    }
    steps
}

pub fn pad_menu_chord(pad: Option<&GamepadPad>) -> bool {
    pad.is_some_and(|pad| {
        pad.button(GamepadButton::RightShoulder) && pad.button(GamepadButton::Start)
    })
}

pub struct PadNav {
    pub actions: Vec<NavAction>,
    pub stick_direction: i8,
}

pub fn pad_actions(
    pad: Option<&GamepadPad>,
    prev: &HashSet<GamepadButton>,
    prev_stick_direction: i8,
) -> PadNav {
    let mut actions = Vec::new();
    let Some(pad) = pad else {
        return PadNav {
            actions,
            stick_direction: 0,
        };
    };
    let pressed = |button| pad.button(button) && !prev.contains(&button);
    if pressed(GamepadButton::DPadDown) || pressed(GamepadButton::RightShoulder) {
        actions.push(NavAction::Focus(1));
    }
    if pressed(GamepadButton::DPadUp) || pressed(GamepadButton::LeftShoulder) {
        actions.push(NavAction::Focus(-1));
    }
    if pressed(GamepadButton::DPadRight) {
        actions.push(NavAction::Focus(1));
    }
    if pressed(GamepadButton::DPadLeft) {
        actions.push(NavAction::Focus(-1));
    }
    if pressed(GamepadButton::South) {
        actions.push(NavAction::Confirm);
    }
    if pressed(GamepadButton::East) {
        actions.push(NavAction::Back);
    }
    if pressed(GamepadButton::Select) || pad_menu_chord(Some(pad)) {
        actions.push(NavAction::Menu);
    }

    let x = pad.axis(GamepadAxis::LeftStickX);
    let y = pad.axis(GamepadAxis::LeftStickY);
    let direction = if y.abs() >= x.abs() {
        axis_direction(y)
    } else {
        axis_direction(x)
    };
    if direction != 0 && direction != prev_stick_direction {
        actions.push(NavAction::Focus(direction));
    }

    PadNav {
        actions,
        stick_direction: direction,
    }
}

fn axis_direction(value: f32) -> i8 {
    if value > 0.5 {
        1
    } else if value < -0.5 {
        -1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_nav_matches_dusklight_keys() {
        let down: HashSet<_> = [PhysicalKey::ArrowDown].into_iter().collect();
        assert_eq!(keyboard_actions(&down, &HashSet::new()), vec![NavAction::Focus(1)]);

        let page_up: HashSet<_> = [PhysicalKey::PageUp].into_iter().collect();
        assert_eq!(
            keyboard_actions(&page_up, &HashSet::new()),
            vec![NavAction::Focus(-1)]
        );

        let escape: HashSet<_> = [PhysicalKey::Escape].into_iter().collect();
        assert_eq!(keyboard_actions(&escape, &HashSet::new()), vec![NavAction::Back]);

        let f1: HashSet<_> = [PhysicalKey::F1].into_iter().collect();
        assert_eq!(keyboard_actions(&f1, &HashSet::new()), vec![NavAction::Menu]);

        let held_enter: HashSet<_> = [PhysicalKey::Enter].into_iter().collect();
        assert!(keyboard_actions(&held_enter, &held_enter).is_empty());
    }

    #[test]
    fn gamepad_nav_matches_dusklight_mapping() {
        let mut pad = GamepadPad {
            id: 0,
            name: String::new(),
            vendor_id: 0,
            product_id: 0,
            pressed: [GamepadButton::DPadDown].into_iter().collect(),
            axes: Default::default(),
        };
        let actions = pad_actions(Some(&pad), &HashSet::new(), 0).actions;
        assert_eq!(actions, vec![NavAction::Focus(1)]);

        pad.pressed = [GamepadButton::East].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new(), 0).actions;
        assert_eq!(actions, vec![NavAction::Back]);

        pad.pressed = [GamepadButton::Select].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new(), 0).actions;
        assert_eq!(actions, vec![NavAction::Menu]);

        pad.pressed = [GamepadButton::RightShoulder].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new(), 0).actions;
        assert_eq!(actions, vec![NavAction::Focus(1)]);

        pad.pressed.clear();
        pad.axes.insert(GamepadAxis::LeftStickY, 1.0);
        let nav = pad_actions(Some(&pad), &HashSet::new(), 0);
        assert_eq!(nav.actions, vec![NavAction::Focus(1)]);
        assert_eq!(nav.stick_direction, 1);
        assert!(pad_actions(Some(&pad), &HashSet::new(), 1).actions.is_empty());
    }
}
