use repose_core::{AlignItems, Alignment, Color, FontWeight, Modifier, PaddingValues, TextAlign, UnitExt, View};
use repose_ui::{BasicTextField, Box, Column, Row, Text, TextFieldConfig, TextStyle, ViewExt, ZStack};

use crate::panel::{Command, List, PanelHost, ease, store_rect};
use crate::theme::{ACCENT, BORDER, POPUP_BG, ROW_BG, ROW_HOVER, ROW_PRESSED, TEXT};
use repose_core::modifier::StateColors;
use repose_ui::{TextFieldState, scroll::{HorizontalScrollArea, ScrollArea}};
use std::cell::RefCell;
use std::rc::Rc;

const WARNING_BG: Color = Color(21, 22, 16, 204);

pub fn icon(glyph: &str, size: f32) -> View {
    Text(glyph.to_string())
        .font_family("Material Symbols Rounded")
        .size(size.sp())
        .color(TEXT)
        .single_line()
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
            .background(WARNING_BG)
            .border(1.dp(), BORDER, 14.dp())
            .clip_rounded(14.dp())
            .width(440.dp()),
    )
    .child(vec![
        Row(Modifier::new().gap(18.dp())).child(vec![
            Text("No Device Assigned".to_string())
                .font_family("Fira Sans Condensed")
                .font_weight(FontWeight::BOLD)
                .size(16.sp())
                .color(ACCENT)
                .single_line(),
            icon("\u{e002}", 18.0),
        ]),
        Text("Configure Port 1 in Settings.".to_string())
            .font_family("Fira Sans")
            .size(20.sp())
            .color(TEXT)
            .single_line(),
    ])
}

pub fn surface<H: PanelHost>(data: &H, modal: bool) -> Modifier {
    let (width, height) = data.dp_size();
    let margin = if width <= 768. || height <= 640. { 16. } else { 64. };
    let width = (width - margin * 2.).max(1.);
    let height = (height - margin * 2.).max(1.);
    let mut modifier = Modifier::new().clip_rounded(14.dp()).background(POPUP_BG)
        .border(2.dp(), BORDER, 14.dp());
    if data.dp_size().1 > 640. {
        modifier = modifier.shadow(25.dp(), 0.dp()).shadow_rounded(14.dp());
    }
    let t = if modal {
        modifier = modifier.width(width.min(640.).dp()).max_height(height.dp());
        ease(data.navigation().modal_opened)
    } else {
        modifier = modifier.width(width.min(1088.).dp()).height(height.min(768.).dp());
        data.navigation().window_alpha()
    };
    modifier.transform_origin(0.5, 0.5).scale(0.9 + t * 0.1).alpha(t)
}

pub fn heading(label: &str, size: f32, color: Color) -> View {
    Text(label.to_uppercase()).font_family("Fira Sans Condensed").font_weight(FontWeight::BOLD)
        .size(size.sp()).color(color).single_line()
}

pub fn section_title(title: &str) -> View {
    heading(title, 22., Color(224, 219, 200, 64)).modifier(Modifier::new().flex_shrink(0.))
}

pub fn style(modifier: Modifier, focus: bool, selected: bool, disabled: bool) -> Modifier {
    let default = if selected { ROW_PRESSED } else if focus { ROW_HOVER } else { ROW_BG };
    modifier.clip_rounded(14.dp()).background(default)
        .state_colors(StateColors { default, hovered: ROW_HOVER, pressed: ROW_PRESSED,
            focused: ROW_HOVER, dragged: ROW_PRESSED, disabled: ROW_BG })
        .border(if focus { 2.dp() } else { 1.dp() }, if focus { ACCENT } else { Color(146, 135, 91, 64) }, 14.dp())
        .alpha(if disabled { 0.35 } else if selected { 1. } else { 0.9 })
}

pub fn bar_strip<H: PanelHost>(data: &H, selected: usize, tabs: Vec<(&str, H::Action)>, menu: bool) -> View {
    let strip = data.navigation().strip.clone();
    strip.scroll.set_show_scrollbar(false);
    strip.reveal(selected);
    if !menu {
        let mut targets = data.navigation().targets.borrow_mut();
        targets.tab = selected;
        targets.tabs.extend(tabs.iter().map(|(_, a)| a.clone()));
    }
    let children = tabs.into_iter().enumerate().map(|(index, (label, action))| {
        let active = index == selected;
        let measured = strip.clone();
        let base = Modifier::new().height(62.dp()).flex_shrink(0.)
            .padding_values(PaddingValues { left: 24.dp(), right: 24.dp(), top: 0.dp(), bottom: 0.dp() })
            .content_alignment(Alignment::Center);
        let modifier = if menu {
            data.navigation().bind(data, base, Command { press: action, adjust: None }, false).0
        } else {
            data.navigation().click(data, base, action)
        };
        let modifier = modifier.on_globally_positioned(move |rect| store_rect(&measured.bounds, index, rect))
            .state_colors(StateColors {
                default: Color(0,0,0,0), hovered: Color(194,164,45,38), pressed: Color(194,164,45,64),
                focused: ROW_HOVER, dragged: ROW_PRESSED, disabled: Color(0,0,0,0),
            });
        let mut items = vec![heading(label, 18., if active || menu { TEXT } else { Color(224,219,200,64) })];
        if active {
            items.push(Box(Modifier::new().absolute().inset(Some(0.dp()),None,Some(0.dp()),Some(0.dp()))
                .height(4.dp()).background(ACCENT)));
        }
        ZStack(modifier).child(items)
    }).collect::<Vec<_>>();
    let viewport = strip.clone();
    HorizontalScrollArea(Modifier::new().weight(1.).height(62.dp())
        .on_globally_positioned(move |rect| viewport.viewport.set(rect)),
        strip.scroll.clone(), Row(Modifier::new().flex_shrink(0.)).child(children))
}

pub fn tab_strip<H: PanelHost>(data: &H, selected: usize, tabs: Vec<(&str, H::Action)>) -> View {
    bar_strip(data, selected, tabs, false)
}

pub fn menu_strip<H: PanelHost>(data: &H, tabs: Vec<(&str, H::Action)>) -> View {
    let t = data.navigation().window_alpha();
    let bar = bar_strip(data, data.navigation().selection().min(tabs.len().saturating_sub(1)), tabs, true);
    let close = data.navigation().click(data, Modifier::new().width(64.dp()).height(64.dp()).content_alignment(Alignment::Center), data.menu_toggle_action());
    Row(Modifier::new().fill_max_width().height(64.dp()).align_items(AlignItems::CENTER)
        .background(POPUP_BG).alpha(t).offset_top(((t - 1.) * 64.).dp()))
        .child(vec![bar, Box(close).child(icon("\u{e5cd}", 24.))])
}


pub fn window<H: PanelHost>(data: &H, title: View, content: View) -> View {
    let close = data.navigation().click(data, Modifier::new().width(62.dp()).height(62.dp())
        .content_alignment(Alignment::Center), data.close_action());
    let toolbar = Row(Modifier::new().fill_max_width().height(62.dp()).flex_shrink(0.)
        .background(Color(217,217,217,26)).align_items(AlignItems::CENTER))
        .child(vec![title, Box(close).child(icon("\u{e5cd}", 24.))]);
    Box(Modifier::new().fill_max_size().content_alignment(Alignment::Center).clickable().focusable(false))
        .child(Column(surface(data, false)).child(vec![
            toolbar,
            Box(Modifier::new().fill_max_width().height(2.dp()).flex_shrink(0.).background(BORDER)),
            Box(Modifier::new().fill_max_width().weight(1.)).child(content),
        ]))
}

pub fn window_box<H: PanelHost>(title: &str, data: &H, content: View) -> View {
    let label = heading(title, 18., TEXT).modifier(Modifier::new().weight(1.).padding(24.dp()));
    window(data, label, content)
}

pub fn tabbed_box<H: PanelHost>(data: &H, strip: View, rows: Vec<View>) -> View {
    window(data, strip, scroll_column(data, rows))
}

pub fn column(list: &Rc<List>, children: Vec<View>) -> View {
    let viewport = list.clone();
    ScrollArea(Modifier::new().fill_max_size().on_globally_positioned(move |rect| viewport.viewport.set(rect)),
        list.scroll.clone(), Column(Modifier::new().fill_max_width().padding(24.dp()).gap(8.dp())).child(children))
}

pub fn scroll_column<H: PanelHost>(data: &H, children: Vec<View>) -> View {
    column(&data.navigation().page.left, children)
}

pub fn panes<H: PanelHost>(data: &H, left: Vec<View>, right: Vec<View>) -> View {
    let page = &data.navigation().page;
    let pane = || Modifier::new().fill_max_height().weight(1.).min_width(0.dp());
    Row(Modifier::new().fill_max_size()).child(vec![
        Box(pane()).child(column(&page.left, left)),
        Box(Modifier::new().width(1.dp()).fill_max_height().background(BORDER)),
        Box(pane()).child(column(&page.right, right)),
    ])
}

pub fn option_button<H: PanelHost>(data: &H, label: &str, selected: bool, action: H::Action) -> View {
    let page = &data.navigation().page;
    if selected && !page.in_right.get() {
        page.right.cursor.set(data.navigation().targets.borrow().options.len());
    }
    let base = Modifier::new().fill_max_width().height(44.dp()).content_alignment(Alignment::Center);
    let (modifier, active) = data.navigation().bind(data, base, Command { press: action, adjust: None }, true);
    Box(style(modifier, active, selected, false))
        .child(Text(label.to_string()).font_family("Fira Sans").size(20.sp()).color(TEXT).single_line())
}

pub fn row_button<H: PanelHost>(label: String, value: String, disabled: bool, data: &H, action: H::Action) -> View {
    control(data, label, value, disabled, false, action, None)
}

pub fn control<H: PanelHost>(data: &H, label: String, value: String, disabled: bool, modified: bool,
    press: H::Action, adjust: Option<[H::Action; 2]>) -> View {
    let base = Modifier::new().fill_max_width().height(44.dp()).flex_shrink(0.).gap(8.dp())
        .align_items(AlignItems::CENTER)
        .padding_values(PaddingValues { left:16.dp(), right:16.dp(), top:8.dp(), bottom:8.dp() });
    let (modifier, focus) = if disabled {
        (base.disabled(), false)
    } else {
        data.navigation().bind(data, base, Command {press, adjust}, false)
    };
    let mut items = vec![heading(&label,18.,TEXT).modifier(Modifier::new().min_width(0.dp()).weight(1.))];
    if !value.is_empty() {
        if value == "›" {
            items.push(icon("\u{e5cc}",22.));
        } else {
            let text = Text(value).font_family("Fira Sans").color(TEXT).size(20.sp())
                .text_align(TextAlign::Right).single_line();
            let text = if modified { text.font_weight(FontWeight::BOLD) } else { text };
            items.push(text.modifier(Modifier::new().min_width(0.dp()).max_width((data.dp_size().0 * 0.22).min(240.).dp())));
        }
    }
    Row(style(modifier, focus, false, disabled)).child(items)
}

pub fn stepper<H: PanelHost>(data: &H, label: &str, value: String, minus: H::Action, plus: H::Action) -> View {
    let base = Modifier::new().fill_max_width().height(44.dp()).align_items(AlignItems::CENTER).gap(8.dp());
    let (modifier, focus) = data.navigation().bind(data, base, Command { press: plus.clone(), adjust: Some([minus.clone(), plus.clone()]) }, false);
    let arrow = |glyph: &str, action| {
        let button = data.navigation().click(data, Modifier::new().width(44.dp()).height(44.dp()).content_alignment(Alignment::Center), action);
        Box(button).child(icon(glyph, 24.))
    };
    Row(style(modifier, focus, false, false)).child(vec![
        heading(label, 18., TEXT).modifier(Modifier::new().weight(1.).padding(8.dp())),
        arrow("\u{e5cb}", minus),
        Text(value).font_family("Fira Sans").size(20.sp()).color(TEXT).single_line(),
        arrow("\u{e5cc}", plus),
    ])
}

pub fn field<H: PanelHost>(data: &H, state: Rc<RefCell<TextFieldState>>, hint: &str,
    submit: impl Fn(String) -> H::Action + 'static) -> View {
    let pending = data.pending();
    let enabled = !data.navigation().closing() && (data.modal().is_none() || data.is_number_field(&state));
    let config = TextFieldConfig {
        enabled,
        focus_tracker: enabled.then(|| data.text_focused().clone()),
        text_style: repose_core::TextStyle {
            font_family: Some("Fira Sans"),
            font_size: 20.sp(),
            color: Some(TEXT),
            ..Default::default()
        },
        line_limits: repose_core::TextFieldLineLimits::SingleLine,
        on_submit: Some(Rc::new(move |value| {
            pending.replace(Some(submit(value)));
            repose_core::request_frame();
        })),
        ..Default::default()
    };
    let modifier = Modifier::new().fill_max_size();
    let modifier = if enabled { modifier.focus_requester(data.navigation().field.clone()) } else { modifier.disabled() };
    Box(Modifier::new().fill_max_width().height(44.dp()).clip_rounded(7.dp()).padding(8.dp()).background(ROW_BG))
        .child(BasicTextField(state, modifier, hint.to_owned(), config))
}

pub fn modal_control<H: PanelHost>(data: &H, modifier: Modifier, action: H::Action, enabled: bool) -> Modifier {
    let mut actions = data.navigation().modal_actions.borrow_mut();
    let index = actions.len();
    actions.push(enabled.then(|| action.clone()));
    let list = data.navigation().modal_list.clone();
    let active = list.cursor.get() == index;
    let measured = list.clone();
    let hover = list.clone();
    let pending = data.pending();
    let modifier = modifier.focusable(false).enabled(enabled && !data.navigation().closing())
        .on_globally_positioned(move |rect| store_rect(&measured.bounds, index, rect))
        .on_pointer_enter(move |event| {
            if event.kind != repose_core::input::PointerKind::Touch { hover.select(index, false); }
        }).on_click(move || {
            list.select(index, false);
            pending.replace(Some(action.clone()));
        });
    style(modifier, active, false, !enabled)
}

