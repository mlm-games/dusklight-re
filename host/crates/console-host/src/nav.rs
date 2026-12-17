use std::collections::HashSet;

use repose_core::input::{GamepadAxis, GamepadButton, GamepadPad, PhysicalKey};

use web_time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavAction {
    Focus(i8),
    Adjust(i8),
    Tab(i8),
    Confirm,
    Back,
    Menu,
}

use NavAction::*;

#[derive(Default)]
pub struct Repeat {
    active: Option<(NavAction, Instant, Instant)>,
}

impl Repeat {
    pub fn update(&mut self, direction: Option<NavAction>, keyboard: bool, now: Instant) -> Option<NavAction> {
        let Some(direction) = direction else {
            self.active = None;
            return None;
        };
        if let Some((action, start, next)) = &mut self.active && *action == direction {
            if now < *next {
                return None;
            }
            let elapsed = (now - *start).as_secs_f32().min(1.0);
            let interval = if keyboard { 0.043 } else { 0.12 - 0.075 * elapsed };
            *next = now + Duration::from_secs_f32(interval);
            return Some(direction);
        }
        self.active = Some((direction, now, now + Duration::from_millis(if keyboard { 650 } else { 320 })));
        Some(direction)
    }
}

pub fn key_direction(held: &HashSet<PhysicalKey>) -> Option<NavAction> {
    use PhysicalKey::*;
    [(ArrowDown, Focus(1)), (ArrowUp, Focus(-1)), (ArrowRight, Adjust(1)), (ArrowLeft, Adjust(-1))]
        .into_iter().find_map(|(key, action)| held.contains(&key).then_some(action))
}

pub fn keyboard_actions(held: &HashSet<PhysicalKey>, prev: &HashSet<PhysicalKey>) -> Vec<NavAction> {
    use PhysicalKey::*;
    let pressed = |key| held.contains(&key) && !prev.contains(&key);
    if pressed(F1) { return vec![Menu]; }
    if pressed(Escape) { return vec![Back]; }
    if pressed(PageUp) { return vec![NavAction::Tab(-1)]; }
    if pressed(PageDown) { return vec![NavAction::Tab(1)]; }
    if pressed(Enter) || pressed(NumpadEnter) || pressed(Space) { return vec![Confirm]; }
    Vec::new()
}

pub fn pad_direction(pad: Option<&GamepadPad>) -> Option<NavAction> {
    use GamepadButton::*;
    let pad = pad?;
    for (button, action) in [(DPadDown, Focus(1)), (DPadUp, Focus(-1)), (DPadRight, Adjust(1)), (DPadLeft, Adjust(-1))] {
        if pad.button(button) { return Some(action); }
    }
    let x = pad.axis(GamepadAxis::LeftStickX);
    let y = pad.axis(GamepadAxis::LeftStickY);
    if y.abs().max(x.abs()) <= 0.5 {
        None
    } else if y.abs() >= x.abs() {
        Some(Focus(-y.signum() as i8))
    } else {
        Some(Adjust(x.signum() as i8))
    }
}

pub fn pad_actions(pad: Option<&GamepadPad>, prev: &HashSet<GamepadButton>) -> Vec<NavAction> {
    use GamepadButton::*;
    let Some(pad) = pad else { return Vec::new() };
    let pressed = |button| pad.button(button) && !prev.contains(&button);
    if pad.button(Start) && pad.button(RightShoulder) {
        return if pressed(Start) || pressed(RightShoulder) { vec![Menu] } else { Vec::new() };
    }
    if pressed(Select) { return vec![Menu]; }
    if pressed(East) { return vec![Back]; }
    if pressed(South) { return vec![Confirm]; }
    if pressed(LeftShoulder) { return vec![Tab(-1)]; }
    if pressed(RightShoulder) { return vec![Tab(1)]; }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_nav_edges() {
        let down: HashSet<_> = [PhysicalKey::ArrowDown].into_iter().collect();
        assert_eq!(key_direction(&down), Some(NavAction::Focus(1)));

        let page_up: HashSet<_> = [PhysicalKey::PageUp].into_iter().collect();
        assert_eq!(
            keyboard_actions(&page_up, &HashSet::new()),
            vec![NavAction::Tab(-1)]
        );

        let escape: HashSet<_> = [PhysicalKey::Escape].into_iter().collect();
        assert_eq!(keyboard_actions(&escape, &HashSet::new()), vec![NavAction::Back]);

        let f1: HashSet<_> = [PhysicalKey::F1].into_iter().collect();
        assert_eq!(keyboard_actions(&f1, &HashSet::new()), vec![NavAction::Menu]);

        let held_enter: HashSet<_> = [PhysicalKey::Enter].into_iter().collect();
        assert!(keyboard_actions(&held_enter, &held_enter).is_empty());
    }

    #[test]
    fn gamepad_nav_edges() {
        let mut pad = GamepadPad {
            id: 0,
            name: String::new(),
            vendor_id: 0,
            product_id: 0,
            pressed: [GamepadButton::DPadDown].into_iter().collect(),
            axes: Default::default(),
        };
        assert_eq!(pad_direction(Some(&pad)), Some(NavAction::Focus(1)));

        pad.pressed = [GamepadButton::East].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new());
        assert_eq!(actions, vec![NavAction::Back]);

        pad.pressed = [GamepadButton::Select].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new());
        assert_eq!(actions, vec![NavAction::Menu]);

        pad.pressed = [GamepadButton::RightShoulder].into_iter().collect();
        let actions = pad_actions(Some(&pad), &HashSet::new());
        assert_eq!(actions, vec![NavAction::Tab(1)]);
        let prev = pad.pressed.clone();
        pad.pressed.insert(GamepadButton::Start);
        assert_eq!(pad_actions(Some(&pad), &prev), vec![Menu]);
        assert!(pad_actions(Some(&pad), &pad.pressed).is_empty());
        pad.pressed.clear();
        pad.axes.insert(GamepadAxis::LeftStickY, 1.0);
        assert_eq!(pad_direction(Some(&pad)), Some(Focus(-1)));
        pad.axes.insert(GamepadAxis::LeftStickY, 0.0);
        pad.axes.insert(GamepadAxis::LeftStickX, -1.0);
        assert_eq!(pad_direction(Some(&pad)), Some(Adjust(-1)));
    }

    #[test]
    fn repeat_never_replays_a_stall() {
        let mut repeat = Repeat::default();
        let start = Instant::now();
        let after = start + Duration::from_secs(3);
        assert_eq!(repeat.update(Some(Focus(1)), false, start), Some(Focus(1)));
        assert_eq!(repeat.update(Some(Focus(1)), false, after), Some(Focus(1)));
        assert_eq!(repeat.update(Some(Focus(1)), false, after), None);
        assert_eq!(repeat.update(Some(Adjust(-1)), false, after), Some(Adjust(-1)));
    }
}
