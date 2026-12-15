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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SelectDiscOrPlay,
    SelectDisc,
    Settings,
    Mods,
    Quit,
    Close,
    Menu,
}

pub const LAUNCHER_ACTIONS: [Action; 4] =
    [Action::SelectDiscOrPlay, Action::Settings, Action::Mods, Action::Quit];

#[derive(Default)]
pub struct State {
    pub hover: [Rc<Cell<bool>>; 4],
    pub focus: Rc<Cell<usize>>,
    pub activation: Rc<Cell<Option<Action>>>,
    pub focused: Rc<Cell<bool>>,
    pub panel: Rc<RefCell<String>>,
    pub render_scale: Rc<Cell<u8>>,
    pub aspect: Rc<Cell<u8>>,
    pub touch_buttons: Rc<Cell<u16>>,
    pub stick: Rc<Cell<[f32; 2]>>,
    pub stick_active: Rc<Cell<bool>>,
    button_bounds: Rc<Cell<[Option<Rect>; LAUNCHER_ACTIONS.len()]>>,
}

impl State {
    pub fn button_hit(&self, point: Vec2) -> Option<usize> {
        self.button_bounds.get().iter().position(|rect| rect.is_some_and(|rect| rect.contains(point)))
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
    let press = state.activation.clone();
    let focused = state.focused.clone();
    let panel = state.panel.clone();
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
            if !disabled && focused.get() && panel.borrow().is_empty() {
                press.set(Some(LAUNCHER_ACTIONS[index]));
                repose_core::request_frame();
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
) -> View {
    let elapsed = std::env::var("DUSK_INTRO_TIME")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(elapsed);
    let fade = body_alpha(elapsed);
    let window_dp_w = sched.size.0 as f32 / sched.scale;
    let window_dp_h = sched.size.1 as f32 / sched.scale;
    let mobile = window_dp_h <= 640.0;
    let mirrored = env_or("DUSK_MIRRORED", "0") == "1";
    let width = menu_width(window_dp_w);

    let version = env_or("DUSK_VERSION", "dev");
    let disc_status = env_or("DUSK_DISC_STATUS", "none");
    let disc_label = match disc_status.as_str() {
        "good" => "Disc ready.",
        "bad" => "Disc unavailable.",
        "mismatch" => "Disc hash mismatch.",
        "unknown" => "Disc not verified.",
        "pending" => "Pending restart.",
        "verifying" => "Verifying disc...",
        _ => "No disc image found.",
    };
    let update_state = env_or("DUSK_UPDATE_STATE", "checking");
    let disc_detail = if disc_status == "none" {
        None
    } else {
        Some(env_or("DUSK_DISC_DETAIL", "Unknown • USA Rev. 0"))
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
    let play_label = if disc_status == "none" { "Select Disc Image" } else { "Play" };
    let labels = [play_label, "Settings", "Mods", "Quit"];
    let mut buttons = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let disabled = false;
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
            if i == 0 && env_or("DUSK_CAN_CYCLE", "0") == "1" {
                ZStack(Modifier::new().width(record_w.dp()).height(54.dp()))
                    .child(vec![
                        button,
                        Box(Modifier::new()
                            .absolute()
                            .inset(Some(-48.dp()), None, None, None))
                        .child(icon("\u{e5cb}", 30.0).color(WHITE)),
                        Box(Modifier::new()
                            .absolute()
                            .inset(None, None, Some(-48.dp()), None))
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
    let panel = state.panel.borrow().clone();
    if !cfg!(target_os = "android") && sched.gamepads.is_empty() && panel.is_empty() {
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(Some(0.dp()), None, Some(0.dp()), Some(40.dp()))
                .content_alignment(Alignment::BottomCenter))
            .child(controller_warning()),
        );
    }
    if !panel.is_empty() {
        let back = state.activation.clone();
        let title = match panel.as_str() {
            "settings" => "SETTINGS",
            "mods" => "MODS",
            other => other,
        };
        let mut panel_rows = vec![glow_text(title.to_string(), 32.0, ACCENT, TextAlign::Left)];
        if panel == "settings" {
            let scale_cell = state.render_scale.clone();
            let scale_label = match state.render_scale.get() {
                1 => "1x",
                2 => "2x",
                3 => "3x",
                _ => "Auto",
            };
            panel_rows.push(settings_row(
                format!("Render scale: {scale_label}"),
                move || scale_cell.set((scale_cell.get() + 1) % 4),
            ));
            let aspect_cell = state.aspect.clone();
            let aspect_label = match state.aspect.get() {
                crate::settings::ASPECT_FIT => "Fit",
                crate::settings::ASPECT_FILL => "Fill",
                _ => "Game",
            };
            panel_rows.push(settings_row(
                format!("Aspect: {aspect_label}"),
                move || aspect_cell.set((aspect_cell.get() + 1) % 3),
            ));
            let disc_activation = state.activation.clone();
            let disc_name = env_or("DUSK_DISC_DETAIL", "None");
            panel_rows.push(settings_row(format!("Disc: {disc_name}"), move || {
                disc_activation.set(Some(Action::SelectDisc));
            }));
        } else if panel == "mods" {
            panel_rows.push(glow_text(
                "No mods loaded.".to_string(),
                20.0,
                MUTED,
                TextAlign::Left,
            ));
        }
        panel_rows.push(
            Box(Modifier::new()
                .width(200.dp())
                .height(54.dp())
                .padding_values(PaddingValues {
                    left: 16.dp(),
                    right: 16.dp(),
                    top: 8.dp(),
                    bottom: 8.dp(),
                })
                .background(MENU_HOVER)
                .clip_rounded(8.dp())
                .content_alignment(Alignment::Center)
                .on_click(move || {
                    back.set(Some(Action::Close));
                    repose_core::request_frame();
                }))
            .child(
                Text("BACK".to_string())
                    .font_family("Fira Sans Condensed")
                    .size(32.sp())
                    .color(WHITE)
                    .single_line(),
            ),
        );
        children.push(
            Box(Modifier::new()
                .absolute()
                .inset(Some(96.dp()), Some(72.dp()), Some(96.dp()), Some(72.dp()))
                .background(POPUP_BG)
                .clip_rounded(14.dp())
                .padding(24.dp()))
            .child(Column(Modifier::new().gap(16.dp())).child(panel_rows)),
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

pub struct OverlayLayout {
    pub stick_center: Vec2,
    pub stick_radius: f32,
    pub buttons: [(u32, Vec2, f32); 8],
}

pub fn overlay_layout(dp_w: f32, dp_h: f32) -> OverlayLayout {
    use crate::abi;
    let stick_center = Vec2 { x: 104.0, y: dp_h - 104.0 };
    let pad = Vec2 { x: dp_w - 104.0, y: dp_h - 104.0 };
    OverlayLayout {
        stick_center,
        stick_radius: 58.0,
        buttons: [
            (abi::BUTTON_A, pad, 34.0),
            (abi::BUTTON_B, Vec2 { x: pad.x - 58.0, y: pad.y + 36.0 }, 24.0),
            (abi::BUTTON_X, Vec2 { x: pad.x + 58.0, y: pad.y - 6.0 }, 24.0),
            (abi::BUTTON_Y, Vec2 { x: pad.x - 6.0, y: pad.y - 56.0 }, 24.0),
            (abi::BUTTON_L, Vec2 { x: 84.0, y: 48.0 }, 30.0),
            (abi::BUTTON_R, Vec2 { x: dp_w - 84.0, y: 48.0 }, 30.0),
            (abi::BUTTON_Z, Vec2 { x: dp_w - 196.0, y: dp_h - 196.0 }, 24.0),
            (abi::BUTTON_START, Vec2 { x: dp_w / 2.0, y: 40.0 }, 22.0),
        ],
    }
}

fn overlay_circle(center: Vec2, r: f32, label: &str, pressed: bool, font_size: f32) -> View {
    Box(Modifier::new()
        .absolute()
        .inset(Some((center.x - r).dp()), Some((center.y - r).dp()), None, None)
        .width((r * 2.0).dp())
        .height((r * 2.0).dp())
        .clip_rounded(r.dp())
        .background(if pressed {
            Color(254, 230, 133, 190)
        } else {
            Color(0, 0, 0, 80)
        })
        .border(2.dp(), Color(255, 255, 255, 90), r.dp())
        .content_alignment(Alignment::Center))
    .child(
        Text(label.to_string())
            .font_family("Fira Sans Condensed")
            .size(font_size.sp())
            .color(if pressed { Color(0, 0, 0, 255) } else { WHITE })
            .single_line(),
    )
}

pub fn touch_overlay(state: &State, dp_w: f32, dp_h: f32) -> View {
    use crate::abi;
    let layout = overlay_layout(dp_w, dp_h);
    let pressed_bits = state.touch_buttons.get() as u32;
    let stick = state.stick.get();
    let mut children = vec![overlay_circle(
        layout.stick_center,
        layout.stick_radius,
        "",
        false,
        20.0,
    )];
    let knob = Vec2 {
        x: layout.stick_center.x + stick[0] * 30.0,
        y: layout.stick_center.y + stick[1] * 30.0,
    };
    children.push(overlay_circle(knob, 27.0, "", state.stick_active.get(), 20.0));
    let labels = [
        (abi::BUTTON_A, "A"),
        (abi::BUTTON_B, "B"),
        (abi::BUTTON_X, "X"),
        (abi::BUTTON_Y, "Y"),
        (abi::BUTTON_L, "L"),
        (abi::BUTTON_R, "R"),
        (abi::BUTTON_Z, "Z"),
        (abi::BUTTON_START, "START"),
    ];
    for (bit, center, r) in layout.buttons {
        let label = labels.iter().find(|(b, _)| *b == bit).map(|(_, l)| *l).unwrap_or("");
        let font_size = if r >= 30.0 { 22.0 } else { 16.0 };
        children.push(overlay_circle(
            center,
            r,
            label,
            pressed_bits & bit != 0,
            font_size,
        ));
    }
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

fn controller_warning() -> View {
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
