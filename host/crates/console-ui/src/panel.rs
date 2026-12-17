use console_host::nav::NavAction;
use repose_core::Modifier;
use repose_ui::TextFieldState;
use repose_core::scroll::{HorizontalScrollState, ScrollState};
use repose_core::Rect;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use web_time::Instant;

pub trait ModalLike<A> {
    fn title(&self) -> &str;
    fn actions(&self) -> &[(String, A)];
    fn vertical(&self, size: (f32, f32)) -> bool;
    fn is_preset(&self) -> bool;
}

pub trait PanelHost {
    type Action: Clone + 'static;
    type Modal: ModalLike<Self::Action>;
    fn location(&self) -> String;
    fn modal(&self) -> Option<&Self::Modal>;
    fn modal_epoch(&self) -> u64;
    fn act(&self, action: Self::Action);
    fn pending(&self) -> Rc<RefCell<Option<Self::Action>>>;
    fn text_focused(&self) -> Rc<Cell<bool>>;
    fn dp_size(&self) -> (f32, f32);
    fn request_field(&self, location: &str) -> bool;
    fn initial_modal_index(&self, modal: &Self::Modal) -> usize;
    fn modal_requests_field(&self) -> bool;
    fn menu_mode(&self) -> bool;
    fn navigation(&self) -> &Navigation<Self::Action>;
    fn is_number_field(&self, state: &Rc<RefCell<TextFieldState>>) -> bool;
    fn menu_toggle_action(&self) -> Self::Action;
    fn close_action(&self) -> Self::Action;
}

#[derive(Default)]
pub struct List {
    pub cursor: Cell<usize>,
    pub viewport: Cell<Rect>,
    pub bounds: RefCell<Vec<Rect>>,
    pub scroll: Rc<ScrollState>,
}

impl List {
    pub fn select(&self, index: usize, reveal: bool) {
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

pub fn reveal_delta(start: f32, size: f32, item: f32, length: f32) -> f32 {
    if size <= 0. || length <= 0. {
        0.
    } else if item < start {
        item - start
    } else {
        (item + length - start - size).max(0.)
    }
}

#[derive(Default)]
pub struct Page {
    pub left: Rc<List>,
    pub right: Rc<List>,
    pub in_right: Cell<bool>,
}

pub struct Command<A> {
    pub press: A,
    pub adjust: Option<[A; 2]>,
}

pub struct Targets<A> {
    pub primary: Vec<Command<A>>,
    pub options: Vec<Command<A>>,
    pub tabs: Vec<A>,
    pub tab: usize,
}

impl<A> Default for Targets<A> {
    fn default() -> Self {
        Self { primary: Vec::new(), options: Vec::new(), tabs: Vec::new(), tab: 0 }
    }
}

#[derive(Default)]
pub struct Strip {
    pub scroll: Rc<HorizontalScrollState>,
    pub viewport: Cell<Rect>,
    pub bounds: RefCell<Vec<Rect>>,
    pub reveal: Cell<bool>,
}

impl Strip {
    pub fn reveal(&self, index: usize) {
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

pub struct Navigation<A> {
    pub pages: HashMap<String, Rc<Page>>,
    pub page: Rc<Page>,
    pub strip: Rc<Strip>,
    pub targets: RefCell<Targets<A>>,
    pub location: String,
    pub opened: Option<Instant>,
    pub modal_opened: Option<Instant>,
    pub modal: Option<String>,
    pub modal_epoch: u64,
    pub modal_list: Rc<List>,
    pub modal_actions: RefCell<Vec<Option<A>>>,
    pub closing: Option<Instant>,
    pub field: repose_core::runtime::FocusRequester,
    pub request_field: bool,
}

impl<A> Default for Navigation<A> {
    fn default() -> Self {
        Self {
            pages: HashMap::new(),
            page: Rc::default(),
            strip: Rc::default(),
            targets: RefCell::default(),
            location: String::new(),
            opened: None,
            modal_opened: None,
            modal: None,
            modal_epoch: 0,
            modal_list: Rc::default(),
            modal_actions: RefCell::default(),
            closing: None,
            field: repose_core::runtime::FocusRequester::new(),
            request_field: false,
        }
    }
}

pub fn store_rect(bounds: &RefCell<Vec<Rect>>, index: usize, rect: Rect) {
    let mut bounds = bounds.borrow_mut();
    if bounds.len() <= index { bounds.resize(index + 1, Rect::default()); }
    bounds[index] = rect;
}

pub fn ease(since: Option<Instant>) -> f32 {
    let t = since.map_or(1., |start| (start.elapsed().as_secs_f32() / 0.2).min(1.));
    if t < 0.5 { 4. * t * t * t } else { 1. - 4. * (1. - t).powi(3) }
}

impl<A: Clone + 'static> Navigation<A> {
    pub fn begin_frame<H: PanelHost<Action = A>>(&mut self, host: &H) {
        let location = host.location();
        let nav = &mut *self;
        let now = Instant::now();
        if nav.location != location {
            nav.closing = None;
            nav.request_field = host.request_field(&location);
            host.text_focused().set(false);
            nav.field = repose_core::runtime::FocusRequester::new();
            if nav.location.split(':').next() != location.split(':').next() {
                nav.opened = Some(now);
                nav.strip = Rc::default();
                host.text_focused().set(false);
            }
            nav.location = location;
            nav.page = nav.pages.entry(nav.location.clone()).or_default().clone();
            nav.page.in_right.set(false);
            nav.strip.reveal.set(true);
        }
        if nav.modal.as_deref() != host.modal().map(|m| m.title())
            || nav.modal_epoch != host.modal_epoch()
        {
            nav.modal = host.modal().map(|m| m.title().to_string());
            nav.modal_epoch = host.modal_epoch();
            nav.modal_opened = Some(now);
            nav.modal_list = Rc::default();
            if let Some(modal) = host.modal() {
                nav.modal_list.cursor.set(host.initial_modal_index(modal));
            }
            nav.request_field = host.modal_requests_field();
            nav.field = repose_core::runtime::FocusRequester::new();
            host.text_focused().set(false);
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
        self.page.in_right.replace(false)
    }

    pub fn start_close(&mut self) {
        self.closing.get_or_insert_with(Instant::now);
    }

    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }

    pub fn finished_close(&mut self) -> bool {
        if self.closing() && ease(self.closing) >= 1. {
            self.closing = None;
            true
        } else {
            false
        }
    }

    pub fn window_alpha(&self) -> f32 {
        let nav = &self;
        if nav.closing.is_some() {
            1. - ease(nav.closing)
        } else {
            ease(nav.opened)
        }
    }

    pub fn choose_option(&self) {
        let nav = &self;
        let count = nav.targets.borrow().options.len();
        if count > 0 {
            nav.page.in_right.set(true);
            let list = &nav.page.right;
            list.select(list.cursor.get().min(count - 1), true);
        }
    }

    pub fn navigate<H: PanelHost<Action = A>>(&self, host: &H, input: NavAction) {
        use NavAction::*;
        let nav = &self;
        let step = |index: usize, by: i8, count: usize| {
            (index as isize + by as isize).rem_euclid(count as isize) as usize
        };
        if let Some(modal) = host.modal() {
            if nav.modal.as_deref() != Some(modal.title()) { return; }
            let actions = nav.modal_actions.borrow();
            let count = actions.len();
            if count == 0 { return; }
            let list = &nav.modal_list;
            let cursor = list.cursor.get().min(count - 1);
            match input {
                Confirm => if let Some(action) = &actions[cursor] { host.act(action.clone()); },
                Adjust(_) if modal.vertical(host.dp_size()) => {}
                Focus(_) if !modal.vertical(host.dp_size()) && count == modal.actions().len() => {}
                Adjust(_) if cursor < count.saturating_sub(modal.actions().len()) => {}
                Focus(by) | Adjust(by) | Tab(by) => {
                    let first = if matches!(input, Adjust(_)) { count.saturating_sub(modal.actions().len()) } else { 0 };
                    let advance = |index| first + step(index - first, by, count - first);
                    let mut next = advance(cursor);
                    while actions[next].is_none() && next != cursor { next = advance(next); }
                    list.select(next, true);
                }
                _ => {}
            }
            return;
        }
        if nav.location != host.location() { return; }
        let targets = nav.targets.borrow();
        if let Tab(by) = input && !targets.tabs.is_empty() {
            let index = step(targets.tab, by, targets.tabs.len());
            host.act(targets.tabs[index].clone());
            return;
        }
        let page = &nav.page;
        let menu = host.menu_mode();
        let (list, commands) = if page.in_right.get() && !targets.options.is_empty() {
            (&page.right, &targets.options)
        } else {
            (&page.left, &targets.primary)
        };
        if commands.is_empty() { return; }
        let index = list.cursor.get().min(commands.len() - 1);
        let command = &commands[index];
        match input {
            Confirm => host.act(command.press.clone()),
            Adjust(by) if !menu => {
                if let Some(actions) = &command.adjust {
                    host.act(actions[usize::from(by > 0)].clone());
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

    pub fn selection(&self) -> usize {
        self.page.left.cursor.get()
    }

    pub fn clamp_selection(&self) {
        let page = &self.page;
        let targets = self.targets.borrow();
        for (list, len) in [(&page.left, targets.primary.len()), (&page.right, targets.options.len())] {
            list.cursor.set(list.cursor.get().min(len.saturating_sub(1)));
        }
        if targets.options.is_empty() { page.in_right.set(false); }
    }

    pub fn bind<H: PanelHost<Action = A>>(&self, host: &H, modifier: Modifier, command: Command<A>, right: bool) -> (Modifier, bool) {
        let page = &self.page;
        let list = if right { &page.right } else { &page.left };
        let mut targets = self.targets.borrow_mut();
        let commands = if right { &mut targets.options } else { &mut targets.primary };
        let index = commands.len();
        let active = list.cursor.get() == index && page.in_right.get() == right;
        let action = command.press.clone();
        commands.push(command);
        let measured = list.clone();
        let hover = page.clone();
        let press = page.clone();
        let pending = host.pending();
        let strip = self.strip.clone();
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
        let modifier = modifier.enabled(host.modal().is_none() && !self.closing())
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

    pub fn click<H: PanelHost<Action = A>>(&self, host: &H, modifier: Modifier, action: A) -> Modifier {
        let pending = host.pending();
        modifier.enabled(host.modal().is_none() && !self.closing()).focusable(false).on_click(move || {
            pending.replace(Some(action.clone()));
            repose_core::request_frame();
        })
    }
}

