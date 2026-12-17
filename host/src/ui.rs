use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;

use repose_core::{
    AlignItems, Alignment, Color, FontWeight, ImageAlignment, ImageFit, ImageHandle,
    LinearGradient, Modifier, PaddingValues, Rect, RenderContext, TextAlign, UnitExt, Vec2, View,
    runtime::Scheduler,
};
use repose_ui::{Box, Column, Image, ImageExt, Row, Text, TextStyle, ViewExt, ZStack};

const TEXT: Color = Color(224, 219, 200, 255);
const WHITE: Color = Color(255, 255, 255, 255);
const BLACK: Color = Color(0, 0, 0, 255);
const TRANSPARENT: Color = Color(0, 0, 0, 0);
const ACCENT: Color = Color(254, 230, 133, 255);
const MUTED: Color = Color(166, 160, 155, 255);
const GLOW: Color = Color(0, 0, 0, 160);
const READY: Color = Color(216, 249, 153, 255);
const DISC_ERROR: Color = Color(255, 201, 201, 255);
const DISC_MISMATCH: Color = Color(255, 214, 167, 255);
const POPUP_BG: Color = Color(20, 20, 20, 240);
const MENU_HOVER: Color = Color(71, 143, 255, 255);

pub struct Assets {
    background: ImageHandle,
    logo: ImageHandle,
}

impl Assets {
    pub fn load(ctx: &RenderContext) -> Self {
        Self {
            background: load_image(ctx, "prelaunch-bg.png"),
            logo: load_image(ctx, "logo.png"),
        }
    }
}

fn load_image(ctx: &RenderContext, name: &str) -> ImageHandle {
    let handle = ctx.alloc_image_handle();
    match crate::assets::image(name) {
        Some(bytes) => ctx.set_image_encoded(handle, bytes.to_vec(), true),
        None => ctx.set_image_rgba8(handle, 1, 1, vec![0, 0, 0, 0], false),
    }
    handle
}

pub fn install_fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for (_name, bytes) in crate::assets::FONTS {
            repose_text::register_font_data(bytes);
        }
    });
}

pub fn density(sched: &repose_core::runtime::Scheduler) -> f32 {
    (sched.scale * repose_core::locals::ui_scale().0).max(0.0001)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SelectDiscOrPlay,
    SelectDisc,
    EditTouchLayout,
    EditorSave,
    EditorReset,
    EditorCancel,
    Settings,
    Mods,
    Quit,
    Close,
    Menu,
    CycleModePrev,
    CycleModeNext,
}

pub const LAUNCHER_ACTIONS: [Action; 4] =
    [Action::SelectDiscOrPlay, Action::Settings, Action::Mods, Action::Quit];

#[derive(Default, Clone)]
pub struct State {
    pub hover: [Rc<Cell<bool>>; 4],
    pub focus: Rc<Cell<usize>>,
    pub activation: Rc<Cell<Option<Action>>>,
    pub focused: Rc<Cell<bool>>,
    pub panel: Rc<RefCell<String>>,
    pub render_scale: Rc<Cell<u8>>,
    pub aspect: Rc<Cell<u8>>,
    pub disc_status: Rc<Cell<i32>>,
    pub disc_detail: Rc<RefCell<String>>,
    pub update_text: Rc<RefCell<String>>,
    pub modes: Rc<RefCell<Vec<(String, String)>>>,
    pub current_mode: Rc<RefCell<String>>,
    pub can_cycle: Rc<Cell<bool>>,
    pub mods_ready: Rc<Cell<bool>>,
    pub touch_snap: Rc<Cell<crate::touch::TouchSnapshot>>,
    pub icons: Rc<RefCell<std::collections::HashMap<u32, (u64, u32, u32, Vec<u8>)>>>,
    pub icon_handles: Rc<RefCell<std::collections::HashMap<u32, (u64, ImageHandle)>>>,
    button_bounds: Rc<Cell<[Option<Rect>; LAUNCHER_ACTIONS.len()]>>,
}

impl State {
    pub fn button_hit(&self, point: Vec2) -> Option<usize> {
        self.button_bounds.get().iter().position(|rect| rect.is_some_and(|rect| rect.contains(point)))
    }

    pub fn button_disabled(&self, index: usize) -> bool {
        index == 2 && !self.mods_ready.get()
            || index == 0 && self.disc_status.get() == 2
    }

    pub fn activate_launcher(&self, index: usize) -> bool {
        if index >= LAUNCHER_ACTIONS.len() || self.button_disabled(index) {
            return false;
        }
        self.activation.set(Some(LAUNCHER_ACTIONS[index]));
        repose_core::request_frame();
        true
    }
}

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| fallback.to_string())
}

fn intro_alpha(elapsed: f32, delay: f32) -> f32 {
    let t = ((elapsed - delay) / 0.3).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn body_alpha(elapsed: f32) -> f32 {
    let t = ((elapsed - 0.2) / 1.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn apply_intro(view: &mut View, elapsed: f32, delay: f32) {
    let alpha = intro_alpha(elapsed, delay);
    if alpha >= 0.999 {
        return;
    }
    let modifier = std::mem::replace(&mut view.modifier, Modifier::new());
    view.modifier = modifier.graphics_layer(alpha).offset(0.dp(), ((1.0 - alpha) * 10.0).dp());
}

fn menu_width(window_dp: f32) -> f32 {
    let max_width = (window_dp * 0.5).max(428.0);
    (window_dp * 856.0 / 1216.0).clamp(428.0, max_width)
}

const MENU_INSET: f32 = 32.0;
const MENU_BOTTOM: f32 = 72.0;

fn mobile_menu_column_width(window_width: f32) -> f32 {
    let menu_width = (window_width - 2.0 * MENU_INSET).max(0.0);
    ((menu_width - 32.0 - 16.0).max(0.0) * 0.5).min(menu_width * 0.48)
}

fn disc_view(status: &str, label: String, compact: bool) -> View {
    let (glyph, color) = match status {
        "good" => (Some('\u{e5ca}'), READY),
        "bad" => (Some('\u{e5cd}'), DISC_ERROR),
        "verifying" => (Some('\u{e8b5}'), WHITE),
        "mismatch" => (Some('\u{e002}'), DISC_MISMATCH),
        "unknown" => (Some('\u{e887}'), Color(224, 219, 200, 166)),
        "pending" => (Some('\u{e863}'), ACCENT),
        _ => (None, TEXT),
    };
    let size = if compact { 15.0 } else { 24.0 };
    let text = glow_text(label, size, color, TextAlign::Left);
    match glyph {
        None => text,
        Some(glyph) => Row(Modifier::new().gap(8.dp()).align_items(AlignItems::CENTER))
            .child(vec![icon(&glyph.to_string(), 24.0).color(color), text]),
    }
}

fn glow_text(text: String, size: f32, color: Color, align: TextAlign) -> View {
    Text(text)
        .color(color)
        .size(size.sp())
        .font_family("Fira Sans")
        .text_align(align)
        .single_line()
        .outlined(0.12, GLOW)
}

fn icon(glyph: &str, size: f32) -> View {
    Text(glyph.to_string())
        .font_family("Material Symbols Rounded")
        .size(size.sp())
        .color(TEXT)
        .single_line()
}


fn button(
    index: usize,
    state_text: String,
    hover: Rc<Cell<bool>>,
    selected: bool,
    state: &State,
    disabled: bool,
    width: f32,
    align: TextAlign,
    compact: bool,
    size: f32,
) -> View {
    let hovered = (hover.get() || selected) && !disabled;
    let brush = if hovered {
        let gold = Color(254, 230, 133, 255);
        if align == TextAlign::Right {
            LinearGradient::horizontal(TRANSPARENT, gold)
        } else {
            LinearGradient::horizontal(gold, TRANSPARENT)
        }
    } else {
        LinearGradient::horizontal(TRANSPARENT, TRANSPARENT)
    };
    let focused = state.focused.clone();
    let panel = state.panel.clone();
    let activation = state.activation.clone();
    let candidate = state.clone();
    let bounds = state.button_bounds.clone();
    Box(Modifier::new()
        .width(width.dp())
        .height(54.dp())
        .padding_values(PaddingValues {
            left: 16.dp(),
            right: 16.dp(),
            top: 8.dp(),
            bottom: 8.dp(),
        })
        .background_brush(brush)
        .clip_rounded(8.dp())
        .alpha(if disabled { 0.65 } else { 1.0 })
        .on_globally_positioned(move |rect| {
            let mut buttons = bounds.get();
            buttons[index] = Some(rect);
            bounds.set(buttons);
        })
        .on_click(move || {
            if focused.get() && panel.borrow().is_empty() {
                candidate.activate_launcher(index);
            }
        }))
    .child(
        Text(state_text.to_uppercase())
            .font_family("Fira Sans Condensed")
            .size(size.sp())
            .text_align(align)
            .single_line()
            .color(if hovered { BLACK } else { WHITE })
            .modifier(Modifier::new().width(if compact { width - 32.0 } else { width }.dp())),
    )
}

fn update_status_view(state: &str, compact: bool) -> View {
    match state {
        "checking" => Text("Checking for updates...".to_string())
            .font_family("Fira Sans")
            .size(if compact { 10.0 } else { 16.0 }.sp())
            .single_line()
            .text_align(TextAlign::Right)
            .color(MUTED),
        "failed" => Text("Failed to check for updates".to_string())
            .font_family("Fira Sans")
            .size(if compact { 10.0 } else { 16.0 }.sp())
            .single_line()
            .text_align(TextAlign::Right)
            .color(MUTED),
        "available" => {
            let tag = env_or("DUSK_UPDATE_TAG", "v1.0.0");
            Row(Modifier::new().gap(2.dp())).child(vec![
                Text(format!("Download {tag}").to_uppercase())
                    .font_family("Fira Sans")
                    .font_weight(FontWeight::BOLD)
                    .size(16.sp())
                    .single_line()
                    .color(READY),
                icon("\u{e5c8}", 18.0).color(READY),
            ])
        }
        _ => Box(Modifier::new().width(1.dp()).height(1.dp())),
    }
}

pub fn view(
    _ctx: &RenderContext,
    sched: &Scheduler,
    assets: &Assets,
    state: &State,
    elapsed: f32,
    show_warning: bool,
) -> View {
    let elapsed = std::env::var("DUSK_INTRO_TIME")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(elapsed);
    let fade = body_alpha(elapsed);
    let window_dp_w = sched.size.0 as f32 / density(sched);
    let window_dp_h = sched.size.1 as f32 / density(sched);
    let mobile = window_dp_h <= 640.0;
    let mirrored = env_or("DUSK_MIRRORED", "0") == "1";
    let width = menu_width(window_dp_w);

    let version = env_or("DUSK_VERSION", "dev");
    let disc_status = match state.disc_status.get() {
        1 => "good",
        2 => "verifying",
        3 => "mismatch",
        4 => "bad",
        5 => "unknown",
        6 => "pending",
        _ => "none",
    };
    let disc_label = match disc_status {
        "good" => "Disc ready.",
        "bad" => "Disc unavailable.",
        "mismatch" => "Disc hash mismatch.",
        "unknown" => "Disc not verified.",
        "pending" => "Pending restart.",
        "verifying" => "Verifying disc...",
        _ => "No disc image found.",
    };
    let update_state = state.update_text.borrow().clone();
    let disc_detail = if disc_status == "none" {
        None
    } else {
        let detail = state.disc_detail.borrow().clone();
        Some(if detail.is_empty() {
            "Unknown • USA Rev. 0".to_string()
        } else {
            detail
        })
    };

    let hero_layout_w = if mobile { mobile_menu_column_width(window_dp_w) } else { width };
    let record_w = if mobile { hero_layout_w } else { 428.0 };
    let eyebrow_size = if window_dp_w >= 1216.0 {
        window_dp_w * 0.02631579
    } else {
        32.0
    };
    let eyebrow = Row(Modifier::new()).child(vec![
        Text("Twilit Realm".to_string())
            .font_family("Alegreya SC")
            .font_weight(FontWeight::BOLD)
            .size(eyebrow_size.sp())
            .single_line()
            .color(TEXT),
        Text(" presents".to_string())
            .font_family("Alegreya SC")
            .size(eyebrow_size.sp())
            .single_line()
            .color(TEXT),
    ]);
    let logo = Image(
        Modifier::new()
            .width(hero_layout_w.dp())
            .height((hero_layout_w * 495.0 / 2310.0).dp()),
        assets.logo,
    )
    .image_fit(ImageFit::FitWidth);
    let mut hero = if mobile {
        logo
    } else {
        Column(Modifier::new().gap(4.dp()).width(hero_layout_w.dp())).child(vec![eyebrow, logo])
    };
    apply_intro(&mut hero, elapsed, 0.1);
    let play_label = if matches!(disc_status, "none" | "bad") {
        "Select Disc Image".to_string()
    } else {
        let current = state.current_mode.borrow().clone();
        let modes = state.modes.borrow();
        if current.is_empty() || current == "vanilla" {
            "Play".to_string()
        } else {
            modes
                .iter()
                .find(|(id, _)| *id == current)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| "Play".to_string())
        }
    };
    let labels = [play_label.as_str(), "Settings", "Mods", "Quit"];
    let mut buttons = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let disabled = state.button_disabled(i);
            let mut button = button(
                i,
                label.to_string(),
                state.hover[i].clone(),
                state.focus.get() == i,
                state,
                disabled,
                record_w,
                if mobile && !mirrored {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                },
                mobile,
                32.0,
            );
            apply_intro(&mut button, elapsed, 0.2 + i as f32 * 0.1);
            if i == 0 && state.can_cycle.get() {
                let prev_activation = state.activation.clone();
                let next_activation = state.activation.clone();
                ZStack(Modifier::new().width(record_w.dp()).height(54.dp()))
                    .child(vec![
                        button,
                        Box(Modifier::new()
                            .absolute()
                            .inset(Some(-48.dp()), None, None, None)
                            .on_click(move || {
                                prev_activation.set(Some(Action::CycleModePrev));
                                repose_core::request_frame();
                            }))
                        .child(icon("\u{e5cb}", 30.0).color(WHITE)),
                        Box(Modifier::new()
                            .absolute()
                            .inset(None, None, Some(-48.dp()), None)
                            .on_click(move || {
                                next_activation.set(Some(Action::CycleModeNext));
                                repose_core::request_frame();
                            }))
                        .child(icon("\u{e5cc}", 30.0).color(WHITE)),
                    ])
            } else {
                button
            }
        })
        .collect::<Vec<_>>();

    let mut disc_rows = vec![disc_view(
        &disc_status,
        disc_label.to_string(),
        mobile,
    )];
    if let Some(detail) = disc_detail {
        disc_rows.push(glow_text(
            detail,
            if mobile { 16.0 } else { 20.0 },
            MUTED,
            TextAlign::Left,
        ));
    }
    let mut disc_info =
        Column(Modifier::new().gap(if mobile { 4.0 } else { 12.0 }.dp())).child(disc_rows);
    apply_intro(&mut disc_info, elapsed, 0.6);

    let mut version_info = Column(
        Modifier::new()
            .gap(if mobile { 4.0 } else { 12.0 }.dp())
            .align_items(AlignItems::END),
    )
    .child(vec![
        glow_text(
            format!("Version {version}"),
            if mobile { 16.0 } else { 24.0 },
            TEXT,
            TextAlign::Right,
        ),
        update_status_view(&update_state, mobile),
    ]);
    apply_intro(&mut version_info, elapsed, 0.7);

    let menu = if mobile {
        None
    } else {
        Some(Column(Modifier::new().gap(48.dp()).width(width.dp())).child(vec![
            hero.clone(),
            Column(Modifier::new().gap(12.dp())).child(buttons.drain(..).collect::<Vec<_>>()),
        ]))
    };

    let left = 96.0;
    let bottom = MENU_BOTTOM;
    let mut children = vec![
        if disc_status == "none" {
            Box(Modifier::new().fill_max_size())
                .child(Image(Modifier::new().fill_max_size(), assets.background)
                    .image_fit(ImageFit::Cover)
                    .image_alignment(if mirrored {
                        ImageAlignment::End
                    } else {
                        ImageAlignment::Begin
                    }))
        } else {
            Box(Modifier::new().fill_max_size())
                .child(Image(Modifier::new().fill_max_size().alpha(0.12), assets.background)
                    .image_fit(ImageFit::Cover)
                    .image_alignment(if mirrored {
                        ImageAlignment::End
                    } else {
                        ImageAlignment::Begin
                    }))
        },
        Box(Modifier::new().fill_max_size().alpha(0.0)),
    ];
    if mobile {
        let hero_inset = MENU_INSET + 32.0;
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(
                    (!mirrored).then_some(hero_inset.dp()),
                    Some(0.dp()),
                    mirrored.then_some(hero_inset.dp()),
                    Some(0.dp()),
                )
                .width(hero_layout_w.dp())
                .content_alignment(Alignment::Center))
            .child(hero),
        );
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(
                    mirrored.then_some(MENU_INSET.dp()),
                    Some(0.dp()),
                    (!mirrored).then_some(MENU_INSET.dp()),
                    Some(0.dp()),
                )
                .content_alignment(Alignment::Center)
                .width(record_w.dp()))
            .child(Column(Modifier::new().gap(12.dp())).child(buttons)),
        );
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(None, Some(32.dp()), Some(32.dp()), None)
                )
            .child(version_info),
        );
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(None, None, Some(32.dp()), Some(32.dp()))
                )
            .child(disc_info),
        );
    } else {
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(
                    if mirrored { None } else { Some(left.dp()) },
                    Some(0.dp()),
                    if mirrored { Some(left.dp()) } else { None },
                    Some(0.dp()),
                )
                .width(width.dp())
                
                .content_alignment(Alignment::CenterStart))
            .child(menu.unwrap()),
        );
        children.push(
            Box(Modifier::new().absolute().inset(
                if mirrored { None } else { Some(left.dp()) },
                None,
                if mirrored { Some(left.dp()) } else { None },
                Some(bottom.dp()),
            )
            )
            .child(disc_info),
        );
        children.push(
            Box(Modifier::new().absolute().inset(
                None,
                None,
                if mirrored { None } else { Some(left.dp()) },
                Some(bottom.dp()),
            )
            )
            .child(version_info),
        );
    }
    if show_warning {
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(Some(0.dp()), None, Some(0.dp()), Some(40.dp()))
                .content_alignment(Alignment::BottomCenter))
            .child(controller_warning()),
        );
    }
    if fade < 1.0 {
        children.push(
            Box(Modifier::new().fill_max_size().background(Color(
                0,
                0,
                0,
                ((1.0 - fade) * 255.0).round() as u8,
            )))
            .child(Box(Modifier::new().fill_max_size())),
        );
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

const CTRL_A: usize = 0;
const CTRL_B: usize = 1;
const CTRL_X: usize = 2;
const CTRL_Y: usize = 3;
const CTRL_Z: usize = 4;
const CTRL_L: usize = 5;
const CTRL_R: usize = 6;
const CTRL_SKIP: usize = 11;

fn icon_handle(state: &State, ctx: &RenderContext, which: u32, rev: u64) -> Option<ImageHandle> {
    if let Some((cached_rev, handle)) = state.icon_handles.borrow().get(&which)
        && *cached_rev == rev
    {
        return Some(*handle);
    }
    let (icon_rev, w, h, rgba) = state.icons.borrow().get(&which)?.clone();
    if icon_rev != rev {
        return None;
    }
    let handle = ctx.alloc_image_handle();
    ctx.set_image_rgba8(handle, w, h, rgba, false);
    state.icon_handles.borrow_mut().insert(which, (rev, handle));
    Some(handle)
}

fn scaled_rect(rect: crate::touch::TouchRect, factor: f32) -> crate::touch::TouchRect {
    let w = rect.w * factor;
    let h = rect.h * factor;
    crate::touch::TouchRect {
        l: rect.l + (rect.w - w) * 0.5,
        t: rect.t + (rect.h - h) * 0.5,
        w,
        h,
    }
}

fn face_button(
    state: &State,
    ctx: &RenderContext,
    snap: &crate::touch::TouchSnapshot,
    index: usize,
    label: &str,
    which_icon: Option<u32>,
    base_bg: Color,
    pressed_bg: Color,
    radius: f32,
    font_size: f32,
) -> View {
    let pressed = snap.ctrl_pressed[index];
    let rect = if pressed {
        scaled_rect(snap.ctrl_rect[index], 0.94)
    } else {
        snap.ctrl_rect[index]
    };
    let has_icon = which_icon.is_some_and(|w| snap.show_icon[w as usize]);
    let mut inner = vec![];
    if let Some(which) = which_icon
        && has_icon
        && let Some(handle) = icon_handle(state, ctx, which, snap.icon_rev[which as usize])
    {
        let icon_w = (rect.w * 0.76).max(1.0);
        let icon_h = (rect.h * 0.76).max(1.0);
        inner.push(
            Box(Modifier::new()
                .width(icon_w.dp())
                .height(icon_h.dp())
                .content_alignment(Alignment::Center))
            .child(
                Image(Modifier::new().fill_max_size(), handle).image_fit(ImageFit::Contain),
            ),
        );
    }
    let letter_color = if has_icon {
        Color(255, 255, 255, 224)
    } else {
        Color(248, 244, 232, 230)
    };
    let letter_size = if has_icon { 13.0 } else { font_size };
    let mut letter_box = if has_icon {
        Box(Modifier::new()
            .absolute()
            .inset(
                Some((rect.w - 20.0).dp()),
                None,
                Some(2.dp()),
                Some(6.dp()),
            )
            .content_alignment(Alignment::Center))
    } else {
        Box(Modifier::new()
            .width(rect.w.dp())
            .height(rect.h.dp())
            .content_alignment(Alignment::Center))
    };
    letter_box = letter_box.child(
        Text(label.to_string())
            .font_family("Fira Sans Condensed")
            .font_weight(FontWeight::BOLD)
            .size(letter_size.sp())
            .color(letter_color)
            .single_line(),
    );
    inner.push(letter_box);
    if let Some(which) = which_icon
        && (which == 1 || which == 2)
        && snap.oil[which as usize] >= 0.0
    {
        let fill_w = (34.0 * snap.oil[which as usize]).max(0.0);
        inner.push(
            Box(Modifier::new()
                .absolute()
                .inset(Some(12.dp()), None, Some((-5.0f32).dp()), None)
                .width(34.dp())
                .height(8.dp())
                .clip_rounded(3.dp())
                .background(Color(18, 14, 10, 179))
                .border(1.dp(), Color(42, 32, 18, 209), 3.dp()))
            .child(
                Box(Modifier::new()
                    .width(fill_w.dp())
                    .height(6.dp())
                    .clip_rounded(2.dp())
                    .background(Color(255, 232, 74, 255))),
            ),
        );
    }
    if let Some(which) = which_icon
        && (which == 1 || which == 2)
        && snap.show_icon[which as usize]
    {
        let count = &snap.count[(which - 1) as usize];
        let end = count.iter().position(|&b| b == 0).unwrap_or(count.len());
        let text = String::from_utf8_lossy(&count[..end]).into_owned();
        if !text.is_empty() {
            inner.push(
                Box(Modifier::new()
                    .absolute()
                    .inset(Some(6.dp()), None, Some(5.dp()), None)
                    .clip_rounded(4.dp())
                    .background(Color(0, 0, 0, 133))
                    .padding_values(PaddingValues {
                        left: 3.dp(),
                        right: 3.dp(),
                        top: 1.dp(),
                        bottom: 1.dp(),
                    }))
                .child(
                    Text(text)
                        .font_family("Fira Sans Condensed")
                        .font_weight(FontWeight::BOLD)
                        .size(12.sp())
                        .color(Color(255, 255, 255, 235))
                        .single_line(),
                ),
            );
        }
    }
    Box(Modifier::new()
        .absolute()
        .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
        .width(rect.w.dp())
        .height(rect.h.dp())
        .clip_rounded(radius.dp())
        .background(if pressed { pressed_bg } else { base_bg })
        .border(
            1.dp(),
            if pressed {
                Color(255, 255, 255, 122)
            } else {
                Color(255, 255, 255, 56)
            },
            radius.dp(),
        )
        .content_alignment(Alignment::Center))
    .child(ZStack(Modifier::new().fill_max_size()).child(inner))
}

fn pill_button(
    rect: crate::touch::TouchRect,
    label: &str,
    pressed: bool,
    active: bool,
    base_bg: Color,
    pressed_bg: Color,
    border_pressed: Color,
    font_size: f32,
) -> View {
    Box(Modifier::new()
        .absolute()
        .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
        .width(rect.w.dp())
        .height(rect.h.dp())
        .clip_rounded(23.dp())
        .background(if pressed || active { pressed_bg } else { base_bg })
        .border(
            1.dp(),
            if pressed || active {
                border_pressed
            } else {
                Color(255, 255, 255, 56)
            },
            23.dp(),
        )
        .content_alignment(Alignment::Center))
    .child(
        Text(label.to_string())
            .font_family("Fira Sans Condensed")
            .font_weight(FontWeight::BOLD)
            .size(font_size.sp())
            .color(Color(248, 244, 232, 230))
            .single_line(),
    )
}

fn glyph_button(
    rect: crate::touch::TouchRect,
    glyph: char,
    pressed: bool,
    in_bar: bool,
) -> View {
    let bg = if pressed {
        Color(63, 78, 90, 173)
    } else if in_bar {
        Color(0, 0, 0, 0)
    } else {
        Color(22, 24, 28, 122)
    };
    Box(Modifier::new()
        .absolute()
        .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
        .width(rect.w.dp())
        .height(rect.h.dp())
        .clip_rounded(if in_bar { 0.dp() } else { 23.dp() })
        .alpha(if pressed { 1.0 } else { 0.55 })
        .background(bg)
        .content_alignment(Alignment::Center))
    .child(icon(&glyph.to_string(), 24.0).color(Color(248, 244, 232, 230)))
}

pub fn touch_overlay(state: &State, ctx: &RenderContext, dp_w: f32, dp_h: f32) -> View {
    let mut snap = state.touch_snap.get();
    if !snap.visible {
        return ZStack(Modifier::new().fill_max_size()).child(vec![]);
    }
    if snap.doc_w > 1.0 && snap.doc_h > 1.0 {
        let sx = dp_w / snap.doc_w;
        let sy = dp_h / snap.doc_h;
        snap.stick_cx *= sx;
        snap.stick_cy *= sy;
        snap.knob_cx *= sx;
        snap.knob_cy *= sy;
        snap.stick_radius *= sx;
        snap.knob_radius *= sx;
        let scale_rect = |rect: &mut crate::touch::TouchRect| {
            rect.l *= sx;
            rect.t *= sy;
            rect.w *= sx;
            rect.h *= sy;
        };
        for rect in snap.ctrl_rect.iter_mut() {
            scale_rect(rect);
        }
        scale_rect(&mut snap.action_bar_rect);
    }
    let mut children = vec![];
    if snap.stick_active {
        let r = snap.stick_radius;
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(
                    Some((snap.stick_cx - r).dp()),
                    Some((snap.stick_cy - r).dp()),
                    None,
                    None,
                )
                .width((r * 2.0).dp())
                .height((r * 2.0).dp())
                .clip_rounded(r.dp())
                .background(Color(18, 20, 24, 89))
                .border(1.dp(), Color(255, 255, 255, 51), r.dp()))
            .child(
                Box(Modifier::new()
                    .width((snap.stick_radius * 0.71).dp())
                    .height((snap.stick_radius * 0.71).dp())
                    .clip_rounded((snap.stick_radius * 0.36).dp())
                    .border(
                        1.dp(),
                        Color(255, 255, 255, 46),
                        (snap.stick_radius * 0.36).dp(),
                    )),
            ),
        );
        let kr = snap.knob_radius;
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(
                    Some((snap.knob_cx - kr).dp()),
                    Some((snap.knob_cy - kr).dp()),
                    None,
                    None,
                )
                .width((kr * 2.0).dp())
                .height((kr * 2.0).dp())
                .clip_rounded(kr.dp())
                .background(Color(238, 236, 226, 140))
                .border(1.dp(), Color(255, 255, 255, 115), kr.dp())),
        );
    }
    if snap.action_bar_visible {
        let rect = snap.action_bar_rect;
        let seg_w = rect.w / 4.0;
        let mut bar_children = vec![];
        let glyphs = ['\u{eb0e}', '\u{f4c9}', '\u{e55b}', '\u{e034}'];
        let pressed_idx = [8usize, 7, 10, 9];
        for (i, glyph) in glyphs.iter().enumerate() {
            let seg = crate::touch::TouchRect {
                l: seg_w * i as f32,
                t: 0.0,
                w: seg_w,
                h: rect.h,
            };
            bar_children.push(glyph_button(
                seg,
                *glyph,
                snap.ctrl_pressed[pressed_idx[i]],
                true,
            ));
            if i < 3 {
                bar_children.push(
                    Box(Modifier::new()
                        .absolute()
                        .inset(
                            Some((seg_w * (i as f32 + 1.0) - 0.5).dp()),
                            Some(((rect.h - 24.0) * 0.5).dp()),
                            None,
                            None,
                        )
                        .width(1.dp())
                        .height(24.dp())
                        .background(Color(255, 255, 255, 46))),
                );
            }
        }
        let radii = if rect.t + rect.h >= dp_h - 0.5 {
            [23.dp(), 23.dp(), 0.dp(), 0.dp()]
        } else {
            [23.dp(); 4]
        };
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
                .width(rect.w.dp())
                .height(rect.h.dp())
                .clip_rounded_radii(radii)
                .background(Color(22, 24, 28, 122))
                .border_radii(1.dp(), Color(255, 255, 255, 56), radii))
            .child(ZStack(Modifier::new().fill_max_size()).child(bar_children)),
        );
    }
    if snap.ctrl_visible[CTRL_SKIP] {
        children.push(glyph_button(
            scaled_rect(snap.ctrl_rect[CTRL_SKIP], if snap.ctrl_pressed[CTRL_SKIP] { 0.94 } else { 1.0 }),
            '\u{e044}',
            snap.ctrl_pressed[CTRL_SKIP],
            false,
        ));
    }
    if snap.ctrl_visible[CTRL_L] {
        children.push(pill_button(
            scaled_rect(snap.ctrl_rect[CTRL_L], if snap.ctrl_pressed[CTRL_L] { 0.94 } else { 1.0 }),
            "L",
            snap.ctrl_pressed[CTRL_L],
            snap.l_active,
            Color(22, 24, 28, 122),
            Color(57, 116, 133, 189),
            Color(128, 222, 234, 184),
            22.0,
        ));
    }
    if snap.ctrl_visible[CTRL_R] {
        children.push(pill_button(
            scaled_rect(snap.ctrl_rect[CTRL_R], if snap.ctrl_pressed[CTRL_R] { 0.94 } else { 1.0 }),
            "R",
            snap.ctrl_pressed[CTRL_R],
            false,
            Color(22, 24, 28, 122),
            Color(63, 78, 90, 173),
            Color(255, 255, 255, 122),
            22.0,
        ));
    }
    if snap.ctrl_visible[CTRL_Z] {
        children.push(face_button(
            state,
            ctx,
            &snap,
            CTRL_Z,
            "Z",
            Some(3),
            Color(118, 79, 158, 148),
            Color(139, 91, 187, 209),
            23.0,
            22.0,
        ));
    }
    let faces = [
        (CTRL_A, "A", None, Color(34, 112, 123, 158), 37.0, 31.0),
        (CTRL_B, "B", Some(0), Color(161, 61, 66, 148), 29.0, 24.0),
        (CTRL_X, "X", Some(1), Color(83, 115, 151, 143), 29.0, 24.0),
        (CTRL_Y, "Y", Some(2), Color(113, 91, 150, 138), 29.0, 24.0),
    ];
    for (index, label, which, bg, radius, font) in faces {
        if !snap.ctrl_visible[index] {
            continue;
        }
        children.push(face_button(
            state,
            ctx,
            &snap,
            index,
            label,
            which,
            bg,
            Color(63, 78, 90, 173),
            radius,
            font,
        ));
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

pub fn touch_editor(
    state: &State,
    editor: &crate::touch::EditorState,
    ctx: &RenderContext,
    dp_w: f32,
    dp_h: f32,
) -> View {
    let mut children = vec![Box(Modifier::new()
        .fill_max_size()
        .background(Color(0, 0, 0, 150)))];
    for (i, entry) in editor.entries.iter().enumerate() {
        let props = crate::touch::ControlProps::from(entry);
        let rect = crate::touch::resolve_layout(&props, dp_w, dp_h);
        let selected = editor.selected == Some(i);
        let label = match entry.control.unwrap_or(usize::MAX) {
            0 => "A",
            1 => "B",
            2 => "X",
            3 => "Y",
            4 => "Z",
            5 => "L",
            6 => "R",
            11 => "SKIP",
            _ => "",
        };
        if entry.id_str() == "actionBar" {
            children.push(
                Box(Modifier::new()
                    .absolute()
                    .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
                    .width(rect.w.dp())
                    .height(rect.h.dp())
                    .clip_rounded(23.dp())
                    .background(if selected {
                        Color(63, 78, 90, 173)
                    } else {
                        Color(22, 24, 28, 122)
                    })
                    .border(
                        2.dp(),
                        if selected { ACCENT } else { Color(255, 255, 255, 56) },
                        23.dp(),
                    )
                    .content_alignment(Alignment::Center))
                .child(
                    Text("Items  FP  Map  Collections".to_string())
                        .font_family("Fira Sans Condensed")
                        .size(14.sp())
                        .color(WHITE)
                        .single_line(),
                ),
            );
        } else {
            let r = (rect.w.min(rect.h)) * 0.5;
            children.push(
                Box(Modifier::new()
                    .absolute()
                    .inset(Some(rect.l.dp()), Some(rect.t.dp()), None, None)
                    .width(rect.w.dp())
                    .height(rect.h.dp())
                    .clip_rounded(r.dp())
                    .background(if selected {
                        Color(63, 78, 90, 173)
                    } else {
                        Color(22, 24, 28, 122)
                    })
                    .border(
                        2.dp(),
                        if selected { ACCENT } else { Color(255, 255, 255, 56) },
                        r.dp(),
                    )
                    .content_alignment(Alignment::Center))
                .child(
                    Text(label.to_string())
                        .font_family("Fira Sans Condensed")
                        .size(20.sp())
                        .color(WHITE)
                        .single_line(),
                ),
            );
        }
        if selected {
            for (_, center) in crate::touch::handle_centers(rect) {
                children.push(
                    Box(Modifier::new()
                        .absolute()
                        .inset(Some((center[0] - 7.0).dp()), Some((center[1] - 7.0).dp()), None, None)
                        .width(14.dp())
                        .height(14.dp())
                        .background(ACCENT)),
                );
            }
        }
    }
    let activation = state.activation.clone();
    let save_a = activation.clone();
    let reset_a = activation.clone();
    let cancel_a = activation.clone();
    let reset_label = "Reset";
    children.push(
        Box(Modifier::new()
            .absolute()
            .inset(Some((dp_w * 0.5 - 180.0).dp()), None, Some(24.dp()), None))
        .child(
            Row(Modifier::new().gap(12.dp())).child(vec![
                Box(Modifier::new()
                    .width(110.dp())
                    .height(48.dp())
                    .clip_rounded(8.dp())
                    .background(ACCENT)
                    .content_alignment(Alignment::Center)
                    .on_click(move || {
                        save_a.set(Some(Action::EditorSave));
                        repose_core::request_frame();
                    }))
                .child(
                    Text("Save".to_string())
                        .font_family("Fira Sans Condensed")
                        .size(20.sp())
                        .color(BLACK)
                        .single_line(),
                ),
                Box(Modifier::new()
                    .width(130.dp())
                    .height(48.dp())
                    .clip_rounded(8.dp())
                    .background(MENU_HOVER)
                    .content_alignment(Alignment::Center)
                    .on_click(move || {
                        reset_a.set(Some(Action::EditorReset));
                        repose_core::request_frame();
                    }))
                .child(
                    Text(reset_label.to_string())
                        .font_family("Fira Sans Condensed")
                        .size(20.sp())
                        .color(WHITE)
                        .single_line(),
                ),
                Box(Modifier::new()
                    .width(110.dp())
                    .height(48.dp())
                    .clip_rounded(8.dp())
                    .background(MENU_HOVER)
                    .content_alignment(Alignment::Center)
                    .on_click(move || {
                        cancel_a.set(Some(Action::EditorCancel));
                        repose_core::request_frame();
                    }))
                .child(
                    Text("Cancel".to_string())
                        .font_family("Fira Sans Condensed")
                        .size(20.sp())
                        .color(WHITE)
                        .single_line(),
                ),
            ]),
        ),
    );
    let _ = ctx;
    ZStack(Modifier::new().fill_max_size()).child(children)
}

fn settings_row(label: String, on_click: impl Fn() + 'static) -> View {
    Box(Modifier::new()
        .width(360.dp())
        .height(54.dp())
        .padding_values(PaddingValues {
            left: 16.dp(),
            right: 16.dp(),
            top: 8.dp(),
            bottom: 8.dp(),
        })
        .background(MENU_HOVER)
        .clip_rounded(8.dp())
        .content_alignment(Alignment::CenterStart)
        .on_click(move || {
            on_click();
            repose_core::request_frame();
        }))
    .child(
        Text(label)
            .font_family("Fira Sans Condensed")
            .size(24.sp())
            .color(WHITE)
            .single_line(),
    )
}

pub fn controller_warning() -> View {
    Column(
        Modifier::new()
            .gap(8.dp())
            .padding_values(PaddingValues {
                left: 24.dp(),
                right: 24.dp(),
                top: 18.dp(),
                bottom: 18.dp(),
            })
            .background(Color(21, 22, 16, 204))
            .border(1.dp(), Color(146, 135, 91, 255), 14.dp())
            .clip_rounded(14.dp())
            .width(440.dp()),
    )
    .child(vec![
        Row(Modifier::new().gap(18.dp())).child(vec![
            Text("No Device Assigned".to_string())
                .font_family("Fira Sans Condensed")
                .font_weight(FontWeight::BOLD)
                .size(16.sp())
                .color(Color(194, 164, 45, 255))
                .single_line(),
            icon("\u{e002}", 18.0).color(ACCENT),
        ]),
        Text("Configure Port 1 in Settings.".to_string())
            .font_family("Fira Sans")
            .size(20.sp())
            .color(TEXT)
            .single_line(),
    ])
}

pub fn log_control(text: &str) {
    if let Ok(path) = std::env::var("DUSK_CONTROL_LOG") {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{text}");
        }
    }
}
