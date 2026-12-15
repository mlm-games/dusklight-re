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

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TouchLayoutEntry {
    pub id: [u8; 24],
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub anchor: i32,
    pub control: i32,
    pub has_control: i32,
}

impl TouchLayoutEntry {
    pub fn id_str(&self) -> &str {
        let end = self.id.iter().position(|&b| b == 0).unwrap_or(self.id.len());
        std::str::from_utf8(&self.id[..end]).unwrap_or("")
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
    pub confirm_reset: bool,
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
