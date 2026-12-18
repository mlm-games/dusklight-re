use console_input as pad;
use glam::Vec2;
use repose_core::input::PointerEventKind;
use serde_json::{Value, json};
use web_time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TouchRect {
    pub l: f32,
    pub t: f32,
    pub w: f32,
    pub h: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TouchSnapshot {
    pub visible: bool,
    pub stick_active: bool,
    pub stick_cstick: bool,
    pub l_active: bool,
    pub action_bar_visible: bool,
    pub stick_cx: f32,
    pub stick_cy: f32,
    pub knob_cx: f32,
    pub knob_cy: f32,
    pub stick_radius: f32,
    pub knob_radius: f32,
    pub ctrl_visible: [bool; 16],
    pub ctrl_pressed: [bool; 16],
    pub ctrl_rect: [TouchRect; 16],
    pub action_bar_rect: TouchRect,
    pub show_icon: [bool; 4],
    pub oil: [f32; 4],
    pub count: [[u8; 16]; 2],
    pub icon_rev: [u64; 4],
    pub doc_w: f32,
    pub doc_h: f32,
}

impl Default for TouchSnapshot {
    fn default() -> Self {
        Self {
            visible: false,
            stick_active: false,
            stick_cstick: false,
            l_active: false,
            action_bar_visible: false,
            stick_cx: 0.0,
            stick_cy: 0.0,
            knob_cx: 0.0,
            knob_cy: 0.0,
            stick_radius: 62.0,
            knob_radius: 24.0,
            ctrl_visible: [false; 16],
            ctrl_pressed: [false; 16],
            ctrl_rect: [TouchRect::default(); 16],
            action_bar_rect: TouchRect::default(),
            show_icon: [false; 4],
            oil: [-1.0; 4],
            count: [[0; 16]; 2],
            icon_rev: [0; 4],
            doc_w: 0.0,
            doc_h: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TouchLayoutEntry {
    pub id: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub anchor: i32,
    pub control: Option<usize>,
}

impl TouchLayoutEntry {
    pub fn id_str(&self) -> &str {
        self.id
    }

    fn load(&mut self, props: &Value) -> Option<()> {
        let number = |key: &str| props[key].as_f64().map(|n| n as f32).filter(|v| v.is_finite());
        let anchor = props["anchor"].as_str()?;
        let next = Self {
            x: number("x")?,
            y: number("y")?,
            w: number("w")?,
            h: number("h")?,
            scale: number("scale")?,
            anchor: ANCHORS.iter().position(|&s| s == anchor)? as i32,
            ..*self
        };
        if next.w > 0.0 && next.h > 0.0 && next.scale > 0.0
            && (next.w * next.scale).is_finite() && (next.h * next.scale).is_finite()
        {
            *self = next;
        }
        Some(())
    }
}

const ANCHORS: [&str; 9] = ["none", "top", "left", "bottom", "right", "topLeft", "topRight", "bottomLeft", "bottomRight"];
const L: usize = 5;
const R: usize = 6;
const FIRST_PERSON: usize = 7;
const MAP: usize = 10;
const BAR: [usize; 4] = [8, FIRST_PERSON, MAP, 9];
const BUTTONS: [u16; 12] = [
    pad::BUTTON_A, pad::BUTTON_B, pad::BUTTON_X, pad::BUTTON_Y, pad::TRIGGER_Z,
    0, pad::TRIGGER_R, 0, pad::BUTTON_UP, pad::BUTTON_START, 0, pad::BUTTON_START,
];

pub fn layout(saved: &Value) -> Vec<TouchLayoutEntry> {
    [
        ("triggerL", 24., 18., 78., 46., ANCHOR_TOP_LEFT, Some(L)),
        ("triggerR", 24., 18., 78., 46., ANCHOR_TOP_RIGHT, Some(R)),
        ("buttonZ", 24., 72., 78., 46., ANCHOR_TOP_RIGHT, Some(4)),
        ("actionBar", 56., 0., 230., 46., ANCHOR_BOTTOM_LEFT, None),
        ("skip", 24., 18., 64., 46., ANCHOR_TOP_RIGHT, Some(11)),
        ("buttonY", 124., 138., 58., 58., ANCHOR_BOTTOM_RIGHT, Some(3)),
        ("buttonX", 28., 144., 58., 58., ANCHOR_BOTTOM_RIGHT, Some(2)),
        ("buttonB", 158., 48., 58., 58., ANCHOR_BOTTOM_RIGHT, Some(1)),
        ("buttonA", 62., 64., 74., 74., ANCHOR_BOTTOM_RIGHT, Some(0)),
    ].into_iter().map(|(id, x, y, w, h, anchor, control)| {
        let mut entry = TouchLayoutEntry { id, x, y, w, h, anchor, control, scale: 1.0 };
        if saved["version"] == 1 {
            entry.load(&saved["controls"][id]);
        }
        entry
    }).collect()
}

pub fn save_layout(entries: &[TouchLayoutEntry]) -> Value {
    let mut controls = json!({});
    for e in entries {
        controls[e.id] = json!({
            "x": e.x, "y": e.y, "w": e.w, "h": e.h, "scale": e.scale,
            "anchor": ANCHORS[e.anchor as usize],
        });
    }
    json!({"version": 1, "controls": controls})
}

impl TouchRect {
    fn contains(self, p: Vec2) -> bool {
        p.x >= self.l && p.y >= self.t && p.x < self.l + self.w && p.y < self.t + self.h
    }
}

#[derive(Clone, Copy)]
struct Press {
    id: u64,
    start: Instant,
    sampled: bool,
    held: bool,
}

#[derive(Clone, Copy)]
struct Drag {
    id: u64,
    start: Vec2,
    current: Vec2,
}

#[derive(Default)]
struct Target {
    pressed: bool,
    latched: bool,
    manual: bool,
    last_tap: Option<Instant>,
}

impl Target {
    fn active(&self) -> bool {
        self.pressed || self.latched || self.manual
    }

    fn press(&mut self, mode: i64, locked: bool, now: Instant) {
        let toggle = mode == 2 || mode == 0 && (self.latched || self.manual ||
            !locked && self.last_tap.is_some_and(|tap| now - tap <= Duration::from_millis(300)));
        *self = Self { pressed: !toggle, manual: toggle && !self.active(), ..Self::default() };
    }

    fn release(&mut self, press: Press, now: Instant) {
        if self.pressed {
            self.last_tap = (now - press.start <= Duration::from_millis(300)).then_some(now);
            self.pressed = false;
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Context {
    pub menu: bool,
    pub aiming: bool,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Default)]
pub struct Gestures {
    pub camera: Vec2,
    pub pointer: Vec<(Vec2, i32)>,
    pub actions: u8,
}

#[derive(Default)]
pub struct Controls {
    pub entries: Vec<TouchLayoutEntry>,
    pub snapshot: TouchSnapshot,
    pub gestures: Gestures,
    context: Context,
    presses: [Option<Press>; 12],
    target: Target,
    movement: Option<Drag>,
    camera: Option<Drag>,
    pointer: Option<u64>,
    taps: u16,
    mode: i64,
}

impl Controls {
    pub fn reset(&mut self) {
        let entries = std::mem::take(&mut self.entries);
        *self = Self { entries, ..Self::default() };
    }

    pub fn prepare(&mut self, mut snap: TouchSnapshot, context: Context, width: f32, height: f32, mode: i64) {
        if mode != self.mode || !snap.ctrl_visible[L] {
            self.target = Target::default();
        }
        self.mode = mode;
        self.context = context;
        snap.doc_w = width;
        snap.doc_h = height;
        snap.stick_radius = 62.;
        snap.knob_radius = 24.;
        for entry in &self.entries {
            let rect = resolve_layout(&ControlProps::from(entry), width, height);
            match entry.control {
                Some(index) => snap.ctrl_rect[index] = rect,
                None => snap.action_bar_rect = rect,
            }
        }
        for i in BAR {
            snap.ctrl_visible[i] = snap.action_bar_visible;
        }
        for (index, press) in self.presses.iter_mut().enumerate() {
            if !snap.visible || !snap.ctrl_visible[index] {
                *press = None;
            }
        }
        if !snap.visible {
            self.target = Target::default();
            self.taps = 0;
        } else if mode == 0 {
            self.target.latched = snap.l_active && (self.target.pressed || self.target.latched);
        }
        if !snap.visible || context.menu {
            self.movement = None;
            self.camera = None;
            self.gestures.camera = Vec2::ZERO;
        } else if context.aiming && !snap.stick_cstick && let Some(drag) = self.movement.take() {
            self.camera.get_or_insert(Drag { start: drag.current, ..drag });
        }
        if !context.menu {
            self.pointer = None;
        }
        self.snapshot = snap;
    }

    fn hit(&self, point: Vec2) -> Option<usize> {
        let snap = &self.snapshot;
        for entry in self.entries.iter().rev() {
            if let Some(i) = entry.control {
                if snap.ctrl_visible[i] && snap.ctrl_rect[i].contains(point) {
                    return Some(i);
                }
            } else if snap.action_bar_visible && snap.action_bar_rect.contains(point) {
                let bar = snap.action_bar_rect;
                return Some(BAR[(((point.x - bar.l) * 4. / bar.w) as usize).min(3)]);
            }
        }
        None
    }

    pub fn event(&mut self, id: u64, kind: PointerEventKind, pixels: Vec2, scale: f32, now: Instant) {
        let point = pixels / scale;
        let snap = &self.snapshot;
        match kind {
            PointerEventKind::Down(_) => {
                if snap.visible && let Some(i) = self.hit(point) {
                    if self.presses[i].is_none() {
                        self.presses[i] = Some(Press { id, start: now, sampled: false, held: false });
                        if i == L {
                            self.target.press(self.mode, snap.l_active, now);
                        }
                    }
                    return;
                }
                if self.context.menu {
                    if self.pointer.is_none() {
                        self.pointer = Some(id);
                        self.gestures.pointer.push((pixels, 1));
                    }
                    return;
                }
                if !snap.visible {
                    return;
                }
                let analog = point.y >= self.context.top / scale + 92.
                    && point.y <= snap.doc_h - self.context.bottom / scale - 30.;
                let left = analog && point.x < snap.doc_w * 0.46;
                let drag = Drag { id, start: point, current: point };
                if left && (!self.context.aiming || snap.stick_cstick) {
                    self.movement.get_or_insert(drag);
                } else if self.context.aiming || analog && point.x > snap.doc_w * 0.52 {
                    self.camera.get_or_insert(drag);
                }
            }
            PointerEventKind::Move => {
                if self.pointer == Some(id) {
                    self.gestures.pointer.push((pixels, 0));
                }
                if let Some(drag) = &mut self.movement && drag.id == id {
                    drag.current = point;
                }
                if let Some(drag) = &mut self.camera && drag.id == id {
                    self.gestures.camera += point - drag.current;
                    drag.current = point;
                }
            }
            PointerEventKind::Up(_) | PointerEventKind::Cancel => {
                let cancel = matches!(kind, PointerEventKind::Cancel);
                if self.pointer == Some(id) {
                    self.pointer = None;
                    self.gestures.pointer.push((pixels, if cancel { 3 } else { 2 }));
                }
                for drag in [&mut self.movement, &mut self.camera] {
                    if drag.is_some_and(|d| d.id == id) {
                        *drag = None;
                    }
                }
                if let Some(i) = self.presses.iter().position(|p| p.is_some_and(|p| p.id == id)) {
                    let press = self.presses[i].take().unwrap();
                    if !cancel && !press.held {
                        if !press.sampled {
                            self.taps |= BUTTONS[i];
                            if i == L && self.target.pressed {
                                self.taps |= pad::TRIGGER_L;
                            }
                        }
                        match i {
                            FIRST_PERSON => self.gestures.actions |= 1,
                            MAP if now - press.start >= Duration::from_millis(450) => self.gestures.actions |= 1 << 3,
                            MAP => self.gestures.actions |= 1 << 2,
                            _ => {}
                        }
                    }
                    if i == L {
                        if cancel {
                            self.target = Target::default();
                        } else {
                            self.target.release(press, now);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn sample(&mut self, now: Instant) -> pad::PadStatus {
        let mut status = pad::PadStatus { button: std::mem::take(&mut self.taps), ..Default::default() };
        let snap = &mut self.snapshot;
        for (i, press) in self.presses.iter_mut().enumerate() {
            snap.ctrl_pressed[i] = press.is_some();
            if let Some(press) = press {
                status.button |= BUTTONS[i];
                press.sampled = true;
                if i == MAP && !press.held && now - press.start >= Duration::from_millis(450) {
                    self.gestures.actions |= 1 << 3;
                    press.held = true;
                }
            }
        }
        snap.l_active |= self.target.active();
        if self.target.active() {
            status.button |= pad::TRIGGER_L;
        }
        if status.button & pad::TRIGGER_L != 0 {
            status.trigger_left = 180;
        }
        if status.button & pad::TRIGGER_R != 0 {
            status.trigger_right = 180;
        }
        snap.stick_active = self.movement.is_some();
        if let Some(drag) = self.movement {
            let delta = (drag.current - drag.start).clamp_length_max(snap.stick_radius);
            snap.stick_cx = drag.start.x;
            snap.stick_cy = drag.start.y;
            snap.knob_cx = drag.start.x + delta.x;
            snap.knob_cy = drag.start.y + delta.y;
            let x = pad::axis_f32_to_i8(delta.x / snap.stick_radius);
            let y = pad::axis_f32_to_i8(-delta.y / snap.stick_radius);
            if snap.stick_cstick {
                (status.substick_x, status.substick_y) = (x, y);
            } else {
                (status.stick_x, status.stick_y) = (x, y);
            }
        }
        status
    }
}

pub const ANCHOR_NONE: i32 = 0;
pub const ANCHOR_TOP: i32 = 1;
pub const ANCHOR_LEFT: i32 = 2;
pub const ANCHOR_BOTTOM: i32 = 3;
pub const ANCHOR_RIGHT: i32 = 4;
pub const ANCHOR_TOP_LEFT: i32 = 5;
pub const ANCHOR_TOP_RIGHT: i32 = 6;
pub const ANCHOR_BOTTOM_LEFT: i32 = 7;
pub const ANCHOR_BOTTOM_RIGHT: i32 = 8;

#[derive(Clone, Copy)]
pub struct ControlProps {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub anchor: i32,
}

impl From<&TouchLayoutEntry> for ControlProps {
    fn from(entry: &TouchLayoutEntry) -> Self {
        Self {
            x: entry.x,
            y: entry.y,
            w: entry.w,
            h: entry.h,
            scale: entry.scale,
            anchor: entry.anchor,
        }
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01
}

pub fn dock_anchor(visual: TouchRect, doc_w: f32, doc_h: f32) -> i32 {
    if doc_w <= 0.0 || doc_h <= 0.0 || visual.w <= 0.0 || visual.h <= 0.0 {
        return ANCHOR_NONE;
    }
    let top = near(visual.t, 0.0);
    let bottom = near(visual.t + visual.h, doc_h);
    let left = near(visual.l, 0.0);
    let right = near(visual.l + visual.w, doc_w);
    match (top, bottom, left, right) {
        (true, _, true, false) => ANCHOR_TOP_LEFT,
        (true, _, false, true) => ANCHOR_TOP_RIGHT,
        (_, true, true, false) => ANCHOR_BOTTOM_LEFT,
        (_, true, false, true) => ANCHOR_BOTTOM_RIGHT,
        (true, _, _, _) => ANCHOR_TOP,
        (_, true, _, _) => ANCHOR_BOTTOM,
        (_, _, true, _) => ANCHOR_LEFT,
        (_, _, _, true) => ANCHOR_RIGHT,
        _ => ANCHOR_NONE,
    }
}

pub fn resolve_anchored_rect(anchor: i32, x: f32, y: f32, w: f32, h: f32, doc_w: f32, doc_h: f32) -> TouchRect {
    match anchor {
        ANCHOR_TOP => TouchRect { l: x * doc_w - w * 0.5, t: y, w, h },
        ANCHOR_BOTTOM => TouchRect { l: x * doc_w - w * 0.5, t: doc_h - y - h, w, h },
        ANCHOR_LEFT => TouchRect { l: x, t: y * doc_h - h * 0.5, w, h },
        ANCHOR_RIGHT => TouchRect { l: doc_w - x - w, t: y * doc_h - h * 0.5, w, h },
        ANCHOR_TOP_LEFT => TouchRect { l: x, t: y, w, h },
        ANCHOR_TOP_RIGHT => TouchRect { l: doc_w - x - w, t: y, w, h },
        ANCHOR_BOTTOM_LEFT => TouchRect { l: x, t: doc_h - y - h, w, h },
        ANCHOR_BOTTOM_RIGHT => TouchRect { l: doc_w - x - w, t: doc_h - y - h, w, h },
        _ => TouchRect { l: x * doc_w - w * 0.5, t: y * doc_h - h * 0.5, w, h },
    }
}

pub fn resolve_layout(props: &ControlProps, doc_w: f32, doc_h: f32) -> TouchRect {
    let vw = props.w * props.scale;
    let vh = props.h * props.scale;
    resolve_anchored_rect(props.anchor, props.x, props.y, vw, vh, doc_w, doc_h)
}

pub fn encode_props(mut props: ControlProps, visual: TouchRect, doc_w: f32, doc_h: f32) -> ControlProps {
    let anchor = dock_anchor(visual, doc_w, doc_h);
    props.anchor = anchor;
    match anchor {
        ANCHOR_TOP => {
            props.x = (visual.l + visual.w * 0.5) / doc_w;
            props.y = visual.t;
        }
        ANCHOR_BOTTOM => {
            props.x = (visual.l + visual.w * 0.5) / doc_w;
            props.y = doc_h - visual.t - visual.h;
        }
        ANCHOR_LEFT => {
            props.x = visual.l;
            props.y = (visual.t + visual.h * 0.5) / doc_h;
        }
        ANCHOR_RIGHT => {
            props.x = doc_w - visual.l - visual.w;
            props.y = (visual.t + visual.h * 0.5) / doc_h;
        }
        ANCHOR_TOP_LEFT => {
            props.x = visual.l;
            props.y = visual.t;
        }
        ANCHOR_TOP_RIGHT => {
            props.x = doc_w - visual.l - visual.w;
            props.y = visual.t;
        }
        ANCHOR_BOTTOM_LEFT => {
            props.x = visual.l;
            props.y = doc_h - visual.t - visual.h;
        }
        ANCHOR_BOTTOM_RIGHT => {
            props.x = doc_w - visual.l - visual.w;
            props.y = doc_h - visual.t - visual.h;
        }
        _ => {
            props.x = (visual.l + visual.w * 0.5) / doc_w;
            props.y = (visual.t + visual.h * 0.5) / doc_h;
        }
    }
    props
}

pub fn min_visual_size(id: &str) -> (f32, f32) {
    match id {
        "actionBar" => (112.0, 36.0),
        "triggerL" | "triggerR" | "buttonZ" | "skip" => (44.0, 32.0),
        _ => (36.0, 36.0),
    }
}

pub fn clamp_visual_rect(id: &str, mut rect: TouchRect, doc_w: f32, doc_h: f32) -> TouchRect {
    let (min_w, min_h) = min_visual_size(id);
    rect.w = rect.w.clamp(min_w.min(doc_w), doc_w);
    rect.h = rect.h.clamp(min_h.min(doc_h), doc_h);
    rect.l = rect.l.clamp(0.0, (doc_w - rect.w).max(0.0));
    rect.t = rect.t.clamp(0.0, (doc_h - rect.h).max(0.0));
    rect
}

#[derive(Clone, Copy, PartialEq)]
pub enum EditHandle {
    Move,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub fn handle_centers(rect: TouchRect) -> [(EditHandle, [f32; 2]); 8] {
    let (l, t, r, b) = (rect.l, rect.t, rect.l + rect.w, rect.t + rect.h);
    let (cx, cy) = ((l + r) * 0.5, (t + b) * 0.5);
    [
        (EditHandle::Left, [l, cy]),
        (EditHandle::Right, [r, cy]),
        (EditHandle::Top, [cx, t]),
        (EditHandle::Bottom, [cx, b]),
        (EditHandle::TopLeft, [l, t]),
        (EditHandle::TopRight, [r, t]),
        (EditHandle::BottomLeft, [l, b]),
        (EditHandle::BottomRight, [r, b]),
    ]
}

pub struct EditorDrag {
    pub index: usize,
    pub touch_id: u64,
    pub start_pointer: [f32; 2],
    pub start_visual: TouchRect,
    pub start_props: ControlProps,
    pub handle: EditHandle,
    pub dragging: bool,
}

pub struct EditorState {
    pub entries: Vec<TouchLayoutEntry>,
    pub selected: Option<usize>,
    pub drag: Option<EditorDrag>,
}

impl TouchLayoutEntry {
    fn apply_props(&mut self, props: ControlProps) {
        self.x = props.x;
        self.y = props.y;
        self.w = props.w;
        self.h = props.h;
        self.scale = props.scale;
        self.anchor = props.anchor;
    }
}

impl EditorState {
    pub fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take()
            && let Some(entry) = self.entries.get_mut(drag.index)
        {
            entry.apply_props(drag.start_props);
        }
    }

    fn begin_drag(&mut self, touch_id: u64, pointer: [f32; 2], w: f32, h: f32) {
        let rect = |index: usize| resolve_layout(&ControlProps::from(&self.entries[index]), w, h);
        let handle = self.selected.and_then(|i| {
            handle_centers(rect(i)).into_iter().find_map(|(handle, center)| {
                (Vec2::from(pointer).distance_squared(center.into()) <= 256.).then_some((i, handle))
            })
        });
        let target = handle.or_else(|| (0..self.entries.len()).rev().find_map(|i| {
            let r = rect(i);
            ((r.l - 4. ..= r.l + r.w + 4.).contains(&pointer[0])
                && (r.t - 4. ..= r.t + r.h + 4.).contains(&pointer[1])).then_some((i, EditHandle::Move))
        }));
        self.selected = target.map(|(index, _)| index);
        self.drag = target.map(|(index, handle)| EditorDrag {
            index, handle, touch_id, start_pointer: pointer, start_visual: rect(index),
            start_props: ControlProps::from(&self.entries[index]), dragging: false,
        });
    }

    pub fn event(&mut self, id: u64, kind: PointerEventKind, point: [f32; 2], w: f32, h: f32) {
        if matches!(kind, PointerEventKind::Down(_)) && self.drag.is_none() {
            self.begin_drag(id, point, w, h);
            return;
        }
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.touch_id == id) else { return };
        if matches!(kind, PointerEventKind::Cancel) {
            self.cancel_drag();
            return;
        }
        drag.dragging |= Vec2::from(point).distance_squared(drag.start_pointer.into()) > 36.;
        if drag.dragging
            && let Some(entry) = self.entries.get_mut(drag.index)
        {
            let (rect, props) = rect_for_edit(drag.handle, drag.start_visual, &drag.start_props, point,
                drag.start_pointer, entry.id_str(), w, h);
            let rect = clamp_visual_rect(entry.id_str(), rect, w, h);
            entry.apply_props(encode_props(edited_props(drag.handle, rect, props), rect, w, h));
        }
        if matches!(kind, PointerEventKind::Up(_)) { self.drag = None; }
    }
}

pub fn rect_for_edit(
    handle: EditHandle,
    start_visual: TouchRect,
    start_props: &ControlProps,
    pointer: [f32; 2],
    start_pointer: [f32; 2],
    id: &str,
    doc_w: f32,
    doc_h: f32,
) -> (TouchRect, ControlProps) {
    let mut props = *start_props;
    let mut rect = start_visual;
    let dx = pointer[0] - start_pointer[0];
    let dy = pointer[1] - start_pointer[1];
    match handle {
        EditHandle::Move => {
            rect.l += dx;
            rect.t += dy;
            return (rect, props);
        }
        EditHandle::Left => {
            let right = start_visual.l + start_visual.w;
            rect.l = pointer[0];
            rect.w = right - rect.l;
        }
        EditHandle::Right => {
            rect.w = pointer[0] - start_visual.l;
        }
        EditHandle::Top => {
            let bottom = start_visual.t + start_visual.h;
            rect.t = pointer[1];
            rect.h = bottom - rect.t;
        }
        EditHandle::Bottom => {
            rect.h = pointer[1] - start_visual.t;
        }
        EditHandle::TopLeft
        | EditHandle::TopRight
        | EditHandle::BottomLeft
        | EditHandle::BottomRight => {
            let left = matches!(handle, EditHandle::TopLeft | EditHandle::BottomLeft);
            let top = matches!(handle, EditHandle::TopLeft | EditHandle::TopRight);
            let fixed = [
                if left { start_visual.l + start_visual.w } else { start_visual.l },
                if top { start_visual.t + start_visual.h } else { start_visual.t },
            ];
            let desired_w = if left { fixed[0] - pointer[0] } else { pointer[0] - fixed[0] };
            let desired_h = if top { fixed[1] - pointer[1] } else { pointer[1] - fixed[1] };
            let (min_w, min_h) = min_visual_size(id);
            let min_ratio = (min_w / start_visual.w.max(1.0)).max(min_h / start_visual.h.max(1.0));
            let max_w = if left { fixed[0] } else { doc_w - fixed[0] };
            let max_h = if top { fixed[1] } else { doc_h - fixed[1] };
            let max_ratio = min_ratio.max((max_w / start_visual.w.max(1.0)).min(max_h / start_visual.h.max(1.0)));
            let ratio = (desired_w / start_visual.w.max(1.0))
                .max(desired_h / start_visual.h.max(1.0))
                .clamp(min_ratio, max_ratio);
            rect.w = start_visual.w * ratio;
            rect.h = start_visual.h * ratio;
            rect.l = if left { fixed[0] - rect.w } else { fixed[0] };
            rect.t = if top { fixed[1] - rect.h } else { fixed[1] };
            props.scale = (start_props.scale * ratio).max(0.25);
            return (rect, props);
        }
    }
    (rect, props)
}

pub fn edited_props(
    handle: EditHandle,
    rect: TouchRect,
    mut props: ControlProps,
) -> ControlProps {
    match handle {
        EditHandle::Left | EditHandle::Right => {
            props.w = rect.w / props.scale.max(0.25);
        }
        EditHandle::Top | EditHandle::Bottom => {
            props.h = rect.h / props.scale.max(0.25);
        }
        _ => {}
    }
    props.w = props.w.max(1.0);
    props.h = props.h.max(1.0);
    props.scale = props.scale.max(0.25);
    props
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> ControlProps {
        ControlProps { x: 0.98, y: 0.98, w: 100.0, h: 50.0, scale: 1.0, anchor: ANCHOR_BOTTOM_RIGHT }
    }

    #[test]
    fn double_tap_latches_then_restarts_the_window() {
        let now = Instant::now();
        let press = |target: &mut Target, at: Instant| target.press(0, false, at);
        let release = |target: &mut Target, start: Instant, at: Instant| {
            target.release(Press { id: 0, start, sampled: false, held: false }, at)
        };

        let mut target = Target::default();
        press(&mut target, now);
        assert!(target.active(), "the first press holds the control");
        release(&mut target, now, now);
        assert!(!target.active());

        let second = now + Duration::from_millis(100);
        press(&mut target, second);
        assert!(target.manual, "a second press inside the window latches it");
        release(&mut target, second, second);
        assert!(target.active(), "a latched control stays active after release");

        let third = now + Duration::from_millis(200);
        press(&mut target, third);
        assert!(!target.active(), "the next press unlatches it");
        assert!(target.last_tap.is_none(), "and the double-tap window restarts");
    }

    #[test]
    fn corner_resize_reproduces_the_clamped_rect() {
        let (doc_w, doc_h) = (320.0, 200.0);
        let start_props = ControlProps { x: 0.0, y: 0.0, w: 15.0, h: 10.0, scale: 1.0, anchor: ANCHOR_TOP_LEFT };
        let start_visual = TouchRect { l: 300.0, t: 180.0, w: 15.0, h: 10.0 };
        let start_pointer = [start_visual.l + start_visual.w, start_visual.t + start_visual.h];
        let pointer = [doc_w + 400.0, doc_h + 400.0];
        let (rect, edit_props) = rect_for_edit(
            EditHandle::BottomRight,
            start_visual,
            &start_props,
            pointer,
            start_pointer,
            "buttonA",
            doc_w,
            doc_h,
        );
        let clamped = clamp_visual_rect("buttonA", rect, doc_w, doc_h);
        let encoded = encode_props(
            edited_props(EditHandle::BottomRight, clamped, edit_props),
            clamped,
            doc_w,
            doc_h,
        );
        let resolved = resolve_layout(&encoded, doc_w, doc_h);
        assert!((resolved.w - clamped.w).abs() < 0.5, "width {} vs {}", resolved.w, clamped.w);
        assert!((resolved.h - clamped.h).abs() < 0.5, "height {} vs {}", resolved.h, clamped.h);
    }
}
