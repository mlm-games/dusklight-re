use std::collections::HashMap;
use std::time::{Duration, Instant};

use repose_core::Vec2;
use repose_core::input::{PointerButton, PointerEventKind};

const FINGER_COUNT: usize = 3;
const MOVE_THRESHOLD: f32 = 12.0;
const MAX_DOWN_SPAN: Duration = Duration::from_millis(180);
const MAX_DURATION: Duration = Duration::from_millis(550);

#[derive(Default)]
pub struct TouchMenuTap {
    starts: HashMap<u64, Vec2>,
    first_down: Option<Instant>,
    failed: bool,
    candidate: bool,
    multiple: bool,
}

impl TouchMenuTap {
    pub fn event(
        &mut self,
        id: u64,
        event: PointerEventKind,
        position: Vec2,
        scale: f32,
        now: Instant,
    ) -> bool {
        match event {
            PointerEventKind::Down(_) => {
                let first = *self.first_down.get_or_insert(now);
                self.failed |= self.candidate
                    || now.duration_since(first) > MAX_DOWN_SPAN
                    || self.starts.contains_key(&id);
                self.starts.insert(id, position);
                self.multiple |= self.starts.len() > 1;
                self.candidate |= self.starts.len() == FINGER_COUNT;
            }
            PointerEventKind::Move | PointerEventKind::Up(_) => {
                let Some(&start) = self.starts.get(&id) else {
                    return false;
                };
                self.failed |= moved_too_far(start, position, scale);
                if matches!(event, PointerEventKind::Up(_)) {
                    self.failed |= !self.candidate;
                    self.starts.remove(&id);
                    if self.starts.is_empty() {
                        return self.finish(now);
                    }
                }
            }
            PointerEventKind::Cancel => {
                self.failed = true;
                self.starts.remove(&id);
                if self.starts.is_empty() {
                    *self = Self::default();
                }
            }
            _ => {}
        }
        false
    }

    pub fn sync_points(
        &mut self,
        points: &[(u64, f32, f32)],
        scale: f32,
        now: Instant,
    ) -> bool {
        let current: std::collections::HashMap<u64, Vec2> = points
            .iter()
            .map(|&(id, x, y)| (id, Vec2 { x, y }))
            .collect();
        let mut fired = false;
        let downs: Vec<u64> = current
            .keys()
            .filter(|id| !self.starts.contains_key(id))
            .copied()
            .collect();
        for id in downs {
            let position = current[&id];
            fired |= self.event(
                id,
                PointerEventKind::Down(PointerButton::Primary),
                position,
                scale,
                now,
            );
        }
        let moves: Vec<u64> = current
            .keys()
            .filter(|id| self.starts.contains_key(id))
            .copied()
            .collect();
        for id in moves {
            let position = current[&id];
            fired |= self.event(id, PointerEventKind::Move, position, scale, now);
        }
        let ups: Vec<u64> = self
            .starts
            .keys()
            .filter(|id| !current.contains_key(id))
            .copied()
            .collect();
        for id in ups {
            let position = self.starts.get(&id).copied().unwrap_or(Vec2 { x: 0.0, y: 0.0 });
            fired |= self.event(
                id,
                PointerEventKind::Up(PointerButton::Primary),
                position,
                scale,
                now,
            );
        }
        fired
    }

    pub fn single_tap_start(&self, id: u64, position: Vec2, scale: f32) -> Option<Vec2> {
        if self.multiple || self.failed {
            return None;
        }
        self.starts.get(&id).copied().filter(|&start| !moved_too_far(start, position, scale))
    }

    fn finish(&mut self, now: Instant) -> bool {
        let held = self.first_down.is_some_and(|first| now.duration_since(first) <= MAX_DURATION);
        let fired = self.candidate && !self.failed && held;
        *self = Self::default();
        fired
    }
}

fn moved_too_far(start: Vec2, position: Vec2, scale: f32) -> bool {
    let threshold = MOVE_THRESHOLD * scale.max(1.0);
    let dx = position.x - start.x;
    let dy = position.y - start.y;
    dx * dx + dy * dy > threshold * threshold
}
