use crate::game_api;
use crate::touch::{TouchRect, TouchSnapshot};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{LazyLock, Mutex};

unsafe extern "C" {
    #[link_name = "_Z22dComIfGp_getLinkPlayerv"]
    fn link_player() -> *const u8;
    #[link_name = "_ZN13mDoGph_gInf_c6mFaderE"]
    static FADER: *const u8;
    #[link_name = "_ZN13mDoGph_gInf_c5mFadeE"]
    static FADING: u8;
    #[link_name = "_Z27dMeter2Info_getWindowStatusv"]
    fn window_status() -> u8;
    #[link_name = "_Z23dComIfGp_isHeapLockFlagv"]
    fn heap_lock() -> u8;
    #[link_name = "_Z20dComIfGp_isPauseFlagv"]
    fn paused() -> u8;
    #[link_name = "_Z22dComIfGp_getMesgStatusv"]
    fn message_status() -> u8;
    #[link_name = "_Z26dComIfGp_isEnableNextStagev"]
    fn next_stage() -> i32;
    #[link_name = "_Z19fopOvlpM_IsDoingReqv"]
    fn overlay_request() -> i32;
    #[link_name = "_Z23dComIfGp_event_runCheckv"]
    fn event_running() -> i32;
    #[link_name = "_Z26dComIfGp_getMsgObjectClassv"]
    fn message() -> *const u8;
    fn dusk_host_talking() -> bool;
    #[link_name = "_Z17dComIfGp_getEventv"]
    fn event() -> *const u8;
    #[link_name = "_Z27dComIfGp_checkPlayerStatus0ij"]
    fn player_status(player: i32, mask: u32) -> u32;
    #[link_name = "_Z23dMeter2Info_isUseButtoni"]
    fn use_button(mask: i32) -> bool;
    fn dusk_host_item_count_label(control: i32, len: *mut usize) -> *const std::ffi::c_char;
    #[link_name = "_ZN4dusk2ui24item_oil_fill_for_buttonENS0_7ControlE"]
    fn oil(control: i32) -> OptionalFill;
    #[link_name = "_ZN13mDoGph_gInf_c7m_minXFE"]
    static MIN_X: f32;
    #[link_name = "_ZN13mDoGph_gInf_c7m_minYFE"]
    static MIN_Y: f32;
    #[link_name = "_ZN13mDoGph_gInf_c8m_widthFE"]
    static WIDTH: f32;
    #[link_name = "_ZN13mDoGph_gInf_c9m_heightFE"]
    static HEIGHT: f32;
}

#[repr(C)]
struct OptionalFill {
    value: std::mem::MaybeUninit<f32>,
    engaged: bool,
}

#[repr(C)]
pub struct EquipTarget {
    rect: TouchRect,
    valid: bool,
}

type Icon = (u64, u32, u32, Vec<u8>);

#[derive(Default)]
struct State {
    snapshot: Option<TouchSnapshot>,
    icons: [Option<Icon>; 4],
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static OVERRIDES: AtomicU16 = AtomicU16::new(0);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static TARGETS: Mutex<[Option<TouchRect>; 4]> = Mutex::new([None; 4]);

pub fn reset() {
    *STATE.lock().unwrap() = State::default();
    OVERRIDES.store(0, Ordering::Relaxed);
    set_layout(None);
}

pub fn set_layout(layout: Option<&TouchSnapshot>) {
    ENABLED.store(layout.is_some(), Ordering::Relaxed);
    let mut targets = TARGETS.lock().unwrap();
    *targets = [None; 4];
    let Some(snap) = layout.filter(|s| s.visible && s.doc_w > 0. && s.doc_h > 0.) else { return };
    for (slot, index) in [2, 3, 4, 1].into_iter().enumerate() {
        if !snap.show_icon[index - 1] { continue; }
        let rect = snap.ctrl_rect[index];
        let (w, h) = if index == 4 { (rect.w.min(rect.h), rect.w.min(rect.h)) } else { (rect.w * 0.76, rect.h * 0.76) };
        targets[slot] = Some(TouchRect {
            l: (rect.l + (rect.w - w) * 0.5) / snap.doc_w,
            t: (rect.t + (rect.h - h) * 0.5) / snap.doc_h,
            w: w / snap.doc_w,
            h: h / snap.doc_h,
        });
    }
}

#[unsafe(export_name = "_ZN4dusk2ui16get_equip_targetEiRNS0_11EquipTargetE")]
pub unsafe extern "C" fn equip_target(slot: i32, out: *mut EquipTarget) -> bool {
    let Some(Some(rect)) = TARGETS.lock().unwrap().get(slot as usize).copied() else { return false };
    if out.is_null() { return false; }
    unsafe {
        out.write(EquipTarget {
            rect: TouchRect { l: MIN_X + rect.l * WIDTH, t: MIN_Y + rect.t * HEIGHT, w: rect.w * WIDTH, h: rect.h * HEIGHT },
            valid: true,
        });
    }
    true
}

#[unsafe(export_name = "_ZN4dusk2ui20set_control_overrideENS0_7ControlENS0_15ControlOverrideE")]
pub extern "C" fn control_override(index: u32, value: i32) {
    let Some(bit) = 1u16.checked_shl(index) else { return };
    if value == 0 { OVERRIDES.fetch_and(!bit, Ordering::Relaxed); }
    else { OVERRIDES.fetch_or(bit, Ordering::Relaxed); }
}

fn visible_controls(aiming: bool) -> (TouchSnapshot, [bool; 4]) {
    let mut snap = TouchSnapshot { visible: true, oil: [-1.; 4], ..Default::default() };
    let overrides = OVERRIDES.load(Ordering::Relaxed);
    let forced = |index: usize| overrides & (1 << index) != 0;
    let (available, wolf, b_enabled) = unsafe {
        let player = link_player();
        let wheel = window_status() == 2;
        let heap = heap_lock();
        let active = !player.is_null() && !FADER.is_null() && FADER.add(8).cast::<i32>().read() == 1 && FADING == 0
            && (heap == 0 || heap == 5 || (wheel && heap == 1)) && (paused() == 0 || wheel)
            && message_status() == 0 && next_stage() == 0 && overlay_request() == 0
            && event_running() == 0 && (message().is_null() || !dusk_host_talking());
        let event = event();
        snap.ctrl_visible[11] = !event.is_null() && event.add(0x129).read() == 1
            && !event.add(0x150).cast::<*const u8>().read().is_null()
            && event.add(0x11e).cast::<u16>().read() & 2 == 0;
        if !player.is_null() {
            snap.l_active = !forced(5) && player.add(0x674).cast::<u32>().read() & 0x11000 != 0;
            snap.stick_cstick = matches!(player.add(0x2cc8).cast::<u16>().read(), 0x5d | 0x260)
                || (aiming && player_status(0, 0x200000) != 0);
        }
        let wolf = !player.is_null() && player.add(0x668).cast::<u32>().read() & 0x2000000 != 0;
        (active, wolf, active && use_button(2))
    };
    snap.ctrl_visible[..2].fill(true);
    for i in 2..=6 { snap.ctrl_visible[i] = available || forced(i); }
    snap.action_bar_visible = available && !snap.ctrl_visible[11];
    (snap, [b_enabled, available && !wolf && !forced(2), available && !wolf && !forced(3), available && !forced(4)])
}

pub fn update(aiming: bool) {
    if !ENABLED.load(Ordering::Relaxed) { return; }
    let (mut snap, enabled) = visible_controls(aiming);
    let previous = STATE.lock().unwrap().icons.each_ref().map(|icon| icon.as_ref().map(|icon| icon.0));
    let mut changed = [None, None, None, None];
    for (i, enabled) in enabled.into_iter().enumerate() {
        if !enabled { continue; }
        let Some((source, rev)) = game_api::icon_source(i as u32) else { continue };
        snap.show_icon[i] = true;
        snap.icon_rev[i] = rev;
        if previous[i] != Some(rev) {
            changed[i] = game_api::touch_icon(&source, rev);
            snap.show_icon[i] = changed[i].is_some();
        }
        if i < 3 {
            let fill = unsafe { oil(i as i32 + 1) };
            if fill.engaged { snap.oil[i] = unsafe { fill.value.assume_init() }.clamp(0., 1.); }
        }
        if i == 1 || i == 2 {
            let mut len = 0usize;
            let ptr = unsafe { dusk_host_item_count_label(i as i32 + 1, &mut len) };
            let text = if ptr.is_null() || len > 1 << 26 {
                String::new()
            } else {
                String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }).into_owned()
            };
            let len = text.len().min(15);
            snap.count[i - 1][..len].copy_from_slice(&text.as_bytes()[..len]);
        }
    }
    let mut state = STATE.lock().unwrap();
    for (slot, update) in state.icons.iter_mut().zip(changed) {
        if update.is_some() { *slot = update; }
    }
    state.snapshot = Some(snap);
}

pub fn touch_snapshot() -> Option<TouchSnapshot> { STATE.lock().unwrap().snapshot }

pub fn touch_icon(which: u32) -> Option<Icon> {
    STATE.lock().unwrap().icons.get(which as usize)?.clone()
}
