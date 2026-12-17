use super::*;
use crate::nav::NavAction;
use repose_core::{Rect, modifier::StateColors, scroll::{HorizontalScrollState, ScrollState}};
use repose_ui::scroll::{HorizontalScrollArea, ScrollArea};
use std::collections::HashMap;
use web_time::Instant;

#[derive(Default)]
struct List {
    cursor: Cell<usize>,
    viewport: Cell<Rect>,
    bounds: RefCell<Vec<Rect>>,
    scroll: Rc<ScrollState>,
}

impl List {
    fn select(&self, index: usize, reveal: bool) {
        self.cursor.set(index);
        if reveal && let Some(rect) = self.bounds.borrow().get(index) {
            let port = self.viewport.get();
            let delta = reveal_delta(port.y, port.h, rect.y, rect.h);
            self.scroll.cancel_fling();
            self.scroll.set_offset(self.scroll.get() + delta);
        }
        repose_core::request_frame();
    }
}

fn reveal_delta(start: f32, size: f32, item: f32, length: f32) -> f32 {
    if size <= 0. || length <= 0. {
        0.
    } else if item < start {
        item - start
    } else {
        (item + length - start - size).max(0.)
    }
}

#[derive(Default)]
struct Page {
    left: Rc<List>,
    right: Rc<List>,
    in_right: Cell<bool>,
}

struct Command {
    press: PanelAction,
    adjust: Option<[PanelAction; 2]>,
}

#[derive(Default)]
struct Targets {
    primary: Vec<Command>,
    options: Vec<Command>,
    tabs: Vec<PanelAction>,
    tab: usize,
}

#[derive(Default)]
struct Strip {
    scroll: Rc<HorizontalScrollState>,
    viewport: Cell<Rect>,
    bounds: RefCell<Vec<Rect>>,
    reveal: Cell<bool>,
}

impl Strip {
    fn reveal(&self, index: usize) {
        if !self.reveal.get() {
            return;
        }
        let port = self.viewport.get();
        if let Some(rect) = self.bounds.borrow().get(index)
            && port.w > 0. && rect.w > 0. && self.scroll.viewport_width() > 0.
        {
            self.reveal.set(false);
            let delta = reveal_delta(port.x, port.w, rect.x, rect.w);
            self.scroll.set_offset(self.scroll.get() + delta);
        }
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    pages: HashMap<String, Rc<Page>>,
    page: Rc<Page>,
    strip: Rc<Strip>,
    targets: RefCell<Targets>,
    location: String,
    opened: Option<Instant>,
    modal_opened: Option<Instant>,
    modal: Option<String>,
    modal_epoch: u64,
    modal_list: Rc<List>,
    modal_actions: RefCell<Vec<Option<PanelAction>>>,
    closing: Option<Instant>,
    field: repose_core::runtime::FocusRequester,
    request_field: bool,
}

impl PanelData {
    fn location(&self) -> String {
        match &self.panel {
            Some(Panel::Settings { tab }) => format!("settings:{tab}"),
            Some(Panel::Mods { online, selected }) => format!("mods:{online}:{}", selected.is_some() || self.catalog.detail.is_some()),
            Some(Panel::Saves { backups_open: true, save_name }) => format!("saves:backups:{save_name}"),
            Some(Panel::Saves { .. }) => "saves".into(),
            Some(Panel::Logs { .. }) => "logs".into(),
            Some(Panel::Console) => "console".into(),
            Some(Panel::Tuner(key)) => format!("tuner:{key}"),
            Some(Panel::Warp { .. }) => "warp".into(),
            Some(Panel::Controller { port, .. }) => format!("controller:{port}"),
            Some(Panel::Achievements) => "achievements".into(),
            Some(Panel::EditorDev { tab, picking }) => format!("editor:{tab}:{}", picking.as_deref().unwrap_or("")),
            None if self.menu_open => "menu".into(),
            None => String::new(),
        }
    }

    pub fn begin_frame(&mut self) {
        let location = self.location();
        let nav = &mut self.navigation;
        let now = Instant::now();
        if nav.location != location {
            nav.closing = None;
            nav.request_field = matches!(self.panel, Some(Panel::Console))
                || matches!(&self.panel, Some(Panel::EditorDev { picking: Some(key), .. }) if key.starts_with("text:"));
            self.text_focused.set(false);
            nav.field = repose_core::runtime::FocusRequester::new();
            if nav.location.split(':').next() != location.split(':').next() {
                nav.opened = Some(now);
                nav.strip = Rc::default();
                self.text_focused.set(false);
            }
            nav.location = location;
            nav.page = nav.pages.entry(nav.location.clone()).or_default().clone();
            nav.page.in_right.set(false);
            nav.strip.reveal.set(true);
        }
        if nav.modal.as_deref() != self.modal.as_ref().map(|m| m.title.as_str())
            || nav.modal_epoch != self.modal_epoch
        {
            nav.modal = self.modal.as_ref().map(|m| m.title.clone());
            nav.modal_epoch = self.modal_epoch;
            nav.modal_opened = Some(now);
            nav.modal_list = Rc::default();
            if let Some(modal) = &self.modal {
                let index = if self.save_import.is_some() { 0 }
                    else if modal.is_preset() { 1 }
                    else if self.number.is_some() { 0 }
                    else { modal.actions.iter().position(|(_, a)| matches!(a, PanelAction::ModalClose)).unwrap_or(0) };
                nav.modal_list.cursor.set(index);
            }
            nav.request_field = self.number.is_some();
            nav.field = repose_core::runtime::FocusRequester::new();
            self.text_focused.set(false);
        }
        if nav.request_field && nav.field.try_request_focus() {
            nav.request_field = false;
        }
        let targets = nav.targets.get_mut();
        targets.primary.clear();
        targets.options.clear();
        targets.tabs.clear();
        targets.tab = 0;
        nav.modal_actions.get_mut().clear();
    }

    pub fn exit_options(&self) -> bool {
        self.navigation.page.in_right.replace(false)
    }

    pub fn start_close(&mut self) {
        self.navigation.closing.get_or_insert_with(Instant::now);
    }

    pub fn closing(&self) -> bool {
        self.navigation.closing.is_some()
    }

    pub fn finished_close(&mut self) -> bool {
        if self.closing() && ease(self.navigation.closing) >= 1. {
            self.navigation.closing = None;
            true
        } else {
            false
        }
    }

    pub(super) fn window_alpha(&self) -> f32 {
        let nav = &self.navigation;
        if nav.closing.is_some() {
            1. - ease(nav.closing)
        } else {
            ease(nav.opened)
        }
    }

    pub fn choose_option(&self) {
        let nav = &self.navigation;
        let count = nav.targets.borrow().options.len();
        if count > 0 {
            nav.page.in_right.set(true);
            let list = &nav.page.right;
            list.select(list.cursor.get().min(count - 1), true);
        }
    }

    pub fn navigate(&self, input: NavAction) {
        use NavAction::*;
        let nav = &self.navigation;
        let step = |index: usize, by: i8, count: usize| {
            (index as isize + by as isize).rem_euclid(count as isize) as usize
        };
        if let Some(modal) = &self.modal {
            if nav.modal.as_deref() != Some(modal.title.as_str()) { return; }
            let actions = nav.modal_actions.borrow();
            let count = actions.len();
            if count == 0 { return; }
            let list = &nav.modal_list;
            let cursor = list.cursor.get().min(count - 1);
            match input {
                Confirm => if let Some(action) = &actions[cursor] { self.act(action.clone()); },
                Adjust(_) if modal.vertical(self.dp_size) => {}
                Focus(_) if !modal.vertical(self.dp_size) && count == modal.actions.len() => {}
                Adjust(_) if cursor < count.saturating_sub(modal.actions.len()) => {}
                Focus(by) | Adjust(by) | Tab(by) => {
                    let first = if matches!(input, Adjust(_)) { count.saturating_sub(modal.actions.len()) } else { 0 };
                    let advance = |index| first + step(index - first, by, count - first);
                    let mut next = advance(cursor);
                    while actions[next].is_none() && next != cursor { next = advance(next); }
                    list.select(next, true);
                }
                _ => {}
            }
            return;
        }
        if nav.location != self.location() { return; }
        let targets = nav.targets.borrow();
        if let Tab(by) = input && !targets.tabs.is_empty() {
            let index = step(targets.tab, by, targets.tabs.len());
            self.act(targets.tabs[index].clone());
            return;
        }
        let page = &nav.page;
        let menu = self.panel.is_none() && self.menu_open;
        let (list, commands) = if page.in_right.get() && !targets.options.is_empty() {
            (&page.right, &targets.options)
        } else {
            (&page.left, &targets.primary)
        };
        if commands.is_empty() { return; }
        let index = list.cursor.get().min(commands.len() - 1);
        let command = &commands[index];
        match input {
            Confirm => self.act(command.press.clone()),
            Adjust(by) if !menu => {
                if let Some(actions) = &command.adjust {
                    self.act(actions[usize::from(by > 0)].clone());
                } else if by < 0 && page.in_right.get() {
                    page.in_right.set(false);
                } else if by > 0 && !page.in_right.get() {
                    self.choose_option();
                }
            }
            Focus(by) | Adjust(by) | Tab(by) => {
                let next = step(index, by, commands.len());
                if !page.in_right.get() {
                    page.right.scroll.set_offset(0.);
                    page.right.cursor.set(0);
                }
                list.select(next, !menu);
                if menu { nav.strip.reveal.set(true); }
            }
            _ => {}
        }
    }

    pub(super) fn selection(&self) -> usize {
        self.navigation.page.left.cursor.get()
    }

    pub(super) fn clamp_selection(&self) {
        let page = &self.navigation.page;
        let targets = self.navigation.targets.borrow();
        for (list, len) in [(&page.left, targets.primary.len()), (&page.right, targets.options.len())] {
            list.cursor.set(list.cursor.get().min(len.saturating_sub(1)));
        }
        if targets.options.is_empty() { page.in_right.set(false); }
    }

    fn bind(&self, modifier: Modifier, command: Command, right: bool) -> (Modifier, bool) {
        let page = &self.navigation.page;
        let list = if right { &page.right } else { &page.left };
        let mut targets = self.navigation.targets.borrow_mut();
        let commands = if right { &mut targets.options } else { &mut targets.primary };
        let index = commands.len();
        let active = list.cursor.get() == index && page.in_right.get() == right;
        let action = command.press.clone();
        commands.push(command);
        let measured = list.clone();
        let hover = page.clone();
        let press = page.clone();
        let pending = self.pending.clone();
        let strip = self.navigation.strip.clone();
        let activate = move |page: &Page| {
            if right {
                page.right.cursor.set(index);
            } else if page.left.cursor.replace(index) != index {
                page.right.scroll.set_offset(0.);
                page.right.cursor.set(0);
            }
            page.in_right.set(right);
            strip.reveal.set(false);
            repose_core::request_frame();
        };
        let enter = activate.clone();
        let modifier = modifier.enabled(self.modal.is_none() && !self.closing())
            .focusable(false)
            .on_globally_positioned(move |rect| store_rect(&measured.bounds, index, rect))
            .on_pointer_enter(move |event| {
                if event.kind != repose_core::input::PointerKind::Touch {
                    enter(&hover);
                }
            })
            .on_click(move || {
                activate(&press);
                pending.replace(Some(action.clone()));
            });
        (modifier, active)
    }

    pub(super) fn click(&self, modifier: Modifier, action: PanelAction) -> Modifier {
        let pending = self.pending.clone();
        modifier.enabled(self.modal.is_none() && !self.closing()).focusable(false).on_click(move || {
            pending.replace(Some(action.clone()));
            repose_core::request_frame();
        })
    }
}

fn store_rect(bounds: &RefCell<Vec<Rect>>, index: usize, rect: Rect) {
    let mut bounds = bounds.borrow_mut();
    if bounds.len() <= index { bounds.resize(index + 1, Rect::default()); }
    bounds[index] = rect;
}

fn ease(since: Option<Instant>) -> f32 {
    let t = since.map_or(1., |start| (start.elapsed().as_secs_f32() / 0.2).min(1.));
    if t < 0.5 { 4. * t * t * t } else { 1. - 4. * (1. - t).powi(3) }
}

fn surface(data: &PanelData, modal: bool) -> Modifier {
    let (width, height) = data.dp_size;
    let margin = if width <= 768. || height <= 640. { 16. } else { 64. };
    let width = (width - margin * 2.).max(1.);
    let height = (height - margin * 2.).max(1.);
    let mut modifier = Modifier::new().clip_rounded(14.dp()).background(POPUP_BG)
        .border(2.dp(), BORDER, 14.dp());
    if data.dp_size.1 > 640. {
        modifier = modifier.shadow(25.dp(), 0.dp()).shadow_rounded(14.dp());
    }
    let t = if modal {
        modifier = modifier.width(width.min(640.).dp()).max_height(height.dp());
        ease(data.navigation.modal_opened)
    } else {
        modifier = modifier.width(width.min(1088.).dp()).height(height.min(768.).dp());
        data.window_alpha()
    };
    modifier.transform_origin(0.5, 0.5).scale(0.9 + t * 0.1).alpha(t)
}

pub(super) fn heading(label: &str, size: f32, color: Color) -> View {
    Text(label.to_uppercase()).font_family("Fira Sans Condensed").font_weight(FontWeight::BOLD)
        .size(size.sp()).color(color).single_line()
}

pub(super) fn section_title(title: &str) -> View {
    heading(title, 22., Color(224, 219, 200, 64)).modifier(Modifier::new().flex_shrink(0.))
}

fn style(modifier: Modifier, focus: bool, selected: bool, disabled: bool) -> Modifier {
    let default = if selected { ROW_PRESSED } else if focus { ROW_HOVER } else { ROW_BG };
    modifier.clip_rounded(14.dp()).background(default)
        .state_colors(StateColors { default, hovered: ROW_HOVER, pressed: ROW_PRESSED,
            focused: ROW_HOVER, dragged: ROW_PRESSED, disabled: ROW_BG })
        .border(if focus { 2.dp() } else { 1.dp() }, if focus { ACCENT } else { Color(146, 135, 91, 64) }, 14.dp())
        .alpha(if disabled { 0.35 } else if selected { 1. } else { 0.9 })
}

fn bar_strip(data: &PanelData, selected: usize, tabs: Vec<(&str, PanelAction)>, menu: bool) -> View {
    let strip = data.navigation.strip.clone();
    strip.scroll.set_show_scrollbar(false);
    strip.reveal(selected);
    if !menu {
        let mut targets = data.navigation.targets.borrow_mut();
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
            data.bind(base, Command { press: action, adjust: None }, false).0
        } else {
            data.click(base, action)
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

pub(super) fn tab_strip(data: &PanelData, selected: usize, tabs: Vec<(&str, PanelAction)>) -> View {
    bar_strip(data, selected, tabs, false)
}

pub(super) fn menu_strip(data: &PanelData, tabs: Vec<(&str, PanelAction)>) -> View {
    let t = data.window_alpha();
    let bar = bar_strip(data, data.selection().min(tabs.len().saturating_sub(1)), tabs, true);
    let close = data.click(Modifier::new().width(64.dp()).height(64.dp()).content_alignment(Alignment::Center), PanelAction::MenuBarToggle);
    Row(Modifier::new().fill_max_width().height(64.dp()).align_items(AlignItems::CENTER)
        .background(POPUP_BG).alpha(t).offset_top(((t - 1.) * 64.).dp()))
        .child(vec![bar, Box(close).child(icon("\u{e5cd}", 24.))])
}

fn icon(glyph: &str, size: f32) -> View {
    Text(glyph.to_owned()).font_family("Material Symbols Rounded").size(size.sp()).color(TEXT).single_line()
}

pub(super) fn window(data: &PanelData, title: View, content: View) -> View {
    let close = data.click(Modifier::new().width(62.dp()).height(62.dp())
        .content_alignment(Alignment::Center), PanelAction::ClosePanel);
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

pub(super) fn window_box(title: &str, data: &PanelData, content: View) -> View {
    let label = heading(title, 18., TEXT).modifier(Modifier::new().weight(1.).padding(24.dp()));
    window(data, label, content)
}

pub(super) fn tabbed_box(data: &PanelData, strip: View, rows: Vec<View>) -> View {
    window(data, strip, scroll_column(data, rows))
}

fn column(list: &Rc<List>, children: Vec<View>) -> View {
    let viewport = list.clone();
    ScrollArea(Modifier::new().fill_max_size().on_globally_positioned(move |rect| viewport.viewport.set(rect)),
        list.scroll.clone(), Column(Modifier::new().fill_max_width().padding(24.dp()).gap(8.dp())).child(children))
}

pub(super) fn scroll_column(data: &PanelData, children: Vec<View>) -> View {
    column(&data.navigation.page.left, children)
}

pub(super) fn panes(data: &PanelData, left: Vec<View>, right: Vec<View>) -> View {
    let page = &data.navigation.page;
    let pane = || Modifier::new().fill_max_height().weight(1.).min_width(0.dp());
    Row(Modifier::new().fill_max_size()).child(vec![
        Box(pane()).child(column(&page.left, left)),
        Box(Modifier::new().width(1.dp()).fill_max_height().background(BORDER)),
        Box(pane()).child(column(&page.right, right)),
    ])
}

pub(super) fn option_button(data: &PanelData, label: &str, selected: bool, action: PanelAction) -> View {
    let page = &data.navigation.page;
    if selected && !page.in_right.get() {
        page.right.cursor.set(data.navigation.targets.borrow().options.len());
    }
    let base = Modifier::new().fill_max_width().height(44.dp()).content_alignment(Alignment::Center);
    let (modifier, active) = data.bind(base, Command { press: action, adjust: None }, true);
    Box(style(modifier, active, selected, false))
        .child(Text(label.to_string()).font_family("Fira Sans").size(20.sp()).color(TEXT).single_line())
}

pub(super) fn row_button(label: String, value: String, disabled: bool, data: &PanelData, action: PanelAction) -> View {
    control(data, label, value, disabled, false, action, None)
}

pub(super) fn control(data: &PanelData, label: String, value: String, disabled: bool, modified: bool,
    press: PanelAction, adjust: Option<[PanelAction; 2]>) -> View {
    let base = Modifier::new().fill_max_width().height(44.dp()).flex_shrink(0.).gap(8.dp())
        .align_items(AlignItems::CENTER)
        .padding_values(PaddingValues { left:16.dp(), right:16.dp(), top:8.dp(), bottom:8.dp() });
    let (modifier, focus) = if disabled {
        (base.disabled(), false)
    } else {
        data.bind(base, Command {press, adjust}, false)
    };
    let mut items = vec![heading(&label,18.,TEXT).modifier(Modifier::new().min_width(0.dp()).weight(1.))];
    if !value.is_empty() {
        if value == "›" {
            items.push(icon("\u{e5cc}",22.));
        } else {
            let text = Text(value).font_family("Fira Sans").color(TEXT).size(20.sp())
                .text_align(TextAlign::Right).single_line();
            let text = if modified { text.font_weight(FontWeight::BOLD) } else { text };
            items.push(text.modifier(Modifier::new().min_width(0.dp()).max_width((data.dp_size.0 * 0.22).min(240.).dp())));
        }
    }
    Row(style(modifier, focus, false, disabled)).child(items)
}

pub(super) fn stepper(data: &PanelData, label: &str, value: String, minus: PanelAction, plus: PanelAction) -> View {
    let base = Modifier::new().fill_max_width().height(44.dp()).align_items(AlignItems::CENTER).gap(8.dp());
    let (modifier, focus) = data.bind(base, Command { press: plus.clone(), adjust: Some([minus.clone(), plus.clone()]) }, false);
    let arrow = |glyph: &str, action| {
        let button = data.click(Modifier::new().width(44.dp()).height(44.dp()).content_alignment(Alignment::Center), action);
        Box(button).child(icon(glyph, 24.))
    };
    Row(style(modifier, focus, false, false)).child(vec![
        heading(label, 18., TEXT).modifier(Modifier::new().weight(1.).padding(8.dp())),
        arrow("\u{e5cb}", minus),
        Text(value).font_family("Fira Sans").size(20.sp()).color(TEXT).single_line(),
        arrow("\u{e5cc}", plus),
    ])
}

pub(super) fn field(data: &PanelData, state: Rc<RefCell<TextFieldState>>, hint: &str,
    submit: impl Fn(String) -> PanelAction + 'static) -> View {
    let pending = data.pending.clone();
    let enabled = !data.closing() && (data.modal.is_none() || Rc::ptr_eq(&state, &data.number_text));
    let config = TextFieldConfig {
        enabled,
        focus_tracker: enabled.then(|| data.text_focused.clone()),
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
    let modifier = if enabled { modifier.focus_requester(data.navigation.field.clone()) } else { modifier.disabled() };
    Box(Modifier::new().fill_max_width().height(44.dp()).clip_rounded(7.dp()).padding(8.dp()).background(ROW_BG))
        .child(BasicTextField(state, modifier, hint.to_owned(), config))
}

fn modal_control(data: &PanelData, modifier: Modifier, action: PanelAction, enabled: bool) -> Modifier {
    let mut actions = data.navigation.modal_actions.borrow_mut();
    let index = actions.len();
    actions.push(enabled.then(|| action.clone()));
    let list = data.navigation.modal_list.clone();
    let active = list.cursor.get() == index;
    let measured = list.clone();
    let hover = list.clone();
    let pending = data.pending.clone();
    let modifier = modifier.focusable(false).enabled(enabled && !data.closing())
        .on_globally_positioned(move |rect| store_rect(&measured.bounds, index, rect))
        .on_pointer_enter(move |event| {
            if event.kind != repose_core::input::PointerKind::Touch { hover.select(index, false); }
        }).on_click(move || {
            list.select(index, false);
            pending.replace(Some(action.clone()));
        });
    style(modifier, active, false, !enabled)
}

fn modal_option(data: &PanelData, label: String, action: crate::saves::Action) -> View {
    let modifier = Modifier::new().fill_max_width().height(44.dp()).flex_shrink(0.).gap(8.dp())
        .align_items(AlignItems::CENTER).padding_values(PaddingValues { left: 16.dp(), right: 16.dp(), top: 8.dp(), bottom: 8.dp() });
    let modifier = modal_control(data, modifier, PanelAction::Save(action), true);
    Row(modifier).child(vec![heading(&label, 18., TEXT).modifier(Modifier::new().weight(1.))])
}

pub(super) fn dialog(data: &PanelData, modal: &Modal) -> View {
    let compact = data.dp_size.1 <= 640.;
    let vertical = modal.vertical(data.dp_size);
    let mut items = vec![heading(&modal.title, 18., BORDER)];
    if !modal.body.is_empty() {
        items.push(Text(modal.body.clone()).font_family("Fira Sans").size(if compact { 17.sp() } else { 20.sp() }).color(WHITE));
    }
    if data.number.is_some() {
        items.push(field(data, data.number_text.clone(), "Value", |_| PanelAction::SaveNumber));
    }
    let buttons = modal.actions.iter().enumerate().map(|(index, (label, action))| {
        let group = if vertical { Modifier::new().fill_max_width() } else { Modifier::new().weight(1.) };
        let base = if modal.is_preset() { Modifier::new().fill_max_width() } else { group.clone() };
        let enabled = !matches!(action, PanelAction::Save(crate::saves::Action::Import))
            || data.save_import.as_ref().is_some_and(|i| i.selected());
        let base = base.height(44.dp()).flex_shrink(0.).content_alignment(Alignment::Center);
        let button = Box(modal_control(data, base, action.clone(), enabled))
            .child(Text(label.clone()).font_family("Fira Sans").size(20.sp()).color(TEXT).single_line());
        if modal.is_preset() {
            let description = if index == 0 {
                "Enhancements disabled to match the GameCube version. Good for speedrunning or simple nostalgia!"
            } else {
                "Graphics & quality of life tweaks, including some from the Wii U version. Our recommended way to play!"
            };
            Column(group.gap(8.dp())).child(vec![button,
                Text(description).font_family("Fira Sans").size(16.sp()).color(TEXT)])
        } else {
            button
        }
    });
    if let Some(import) = &data.save_import {
        if import.choices().len() > 1 {
            items.push(Column(Modifier::new().gap(6.dp())).child(import.choices().enumerate().map(|(index, (name, on))| {
                modal_option(data, format!("{} {name}", if on { "☑" } else { "☐" }),
                    crate::saves::Action::Toggle(index))
            }).collect::<Vec<_>>()));
        }
        if !import.versions.is_empty() {
            items.push(Text(format!("Included mod data: {}", import.versions.join(", ")))
                .font_family("Fira Sans").size(14.sp()).color(TEXT));
        }
        if import.can_keep_mods() {
            items.push(modal_option(data, format!("Keep existing mod data {}", if import.keep_mods { "✓" } else { "" }),
                crate::saves::Action::KeepMods));
        }
    }
    let buttons = buttons.collect::<Vec<_>>();
    let group = Modifier::new().fill_max_width().flex_shrink(0.).gap(12.dp());
    items.push(if vertical { Column(group).child(buttons) } else { Row(group).child(buttons) });
    let viewport = data.navigation.modal_list.clone();
    let content = Column(Modifier::new().fill_max_width().padding(if compact {16.dp()} else {24.dp()})
        .gap(if compact {12.dp()} else {20.dp()})).child(items);
    let dialog = ScrollArea(surface(data, true).on_globally_positioned(move |rect| viewport.viewport.set(rect)),
        data.navigation.modal_list.scroll.clone(), content);
    Box(Modifier::new().fill_max_size().background(Color(0,0,0,100)).clickable().focusable(false)
        .content_alignment(Alignment::Center)).child(dialog)
}
