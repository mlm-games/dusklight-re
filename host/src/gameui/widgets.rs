use super::*;
use crate::nav::NavAction;
use repose_core::modifier::StateColors;
use repose_ui::scroll::{HorizontalScrollArea, ScrollArea};

use console_ui::panel::{Command, List, ModalLike, PanelHost, ease, store_rect};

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
        let nav = std::mem::take(&mut self.navigation);
        let mut nav = nav;
        nav.begin_frame(self);
        self.navigation = nav;
    }

    pub fn exit_options(&self) -> bool { self.navigation.exit_options() }
    pub fn start_close(&mut self) { self.navigation.start_close() }
    pub fn closing(&self) -> bool { self.navigation.closing() }
    pub fn finished_close(&mut self) -> bool { self.navigation.finished_close() }
    pub(super) fn window_alpha(&self) -> f32 { self.navigation.window_alpha() }
    pub fn choose_option(&self) { self.navigation.choose_option() }
    pub fn navigate(&self, input: NavAction) { self.navigation.navigate(self, input) }
    pub(super) fn selection(&self) -> usize { self.navigation.selection() }
    pub(super) fn clamp_selection(&self) { self.navigation.clamp_selection() }
    fn bind(&self, modifier: Modifier, command: Command<PanelAction>, right: bool) -> (Modifier, bool) {
        self.navigation.bind(self, modifier, command, right)
    }
    pub(super) fn click(&self, modifier: Modifier, action: PanelAction) -> Modifier {
        self.navigation.click(self, modifier, action)
    }
}

impl ModalLike<PanelAction> for Modal {
    fn title(&self) -> &str { &self.title }
    fn actions(&self) -> &[(String, PanelAction)] { &self.actions }
    fn vertical(&self, size: (f32, f32)) -> bool { Modal::vertical(self, size) }
    fn is_preset(&self) -> bool { Modal::is_preset(self) }
}

impl PanelHost for PanelData {
    type Action = PanelAction;
    type Modal = Modal;
    fn location(&self) -> String { PanelData::location(self) }
    fn modal(&self) -> Option<&Modal> { self.modal.as_ref() }
    fn modal_epoch(&self) -> u64 { self.modal_epoch }
    fn act(&self, action: PanelAction) { PanelData::act(self, action) }
    fn pending(&self) -> Rc<RefCell<Option<PanelAction>>> { self.pending.clone() }
    fn text_focused(&self) -> Rc<Cell<bool>> { self.text_focused.clone() }
    fn dp_size(&self) -> (f32, f32) { self.dp_size }
    fn request_field(&self, _location: &str) -> bool {
        matches!(self.panel, Some(Panel::Console))
            || matches!(&self.panel, Some(Panel::EditorDev { picking: Some(key), .. }) if key.starts_with("text:"))
    }
    fn initial_modal_index(&self, modal: &Modal) -> usize {
        if self.save_import.is_some() { 0 }
        else if modal.is_preset() { 1 }
        else if self.number.is_some() { 0 }
        else { modal.actions.iter().position(|(_, a)| matches!(a, PanelAction::ModalClose)).unwrap_or(0) }
    }
    fn modal_requests_field(&self) -> bool { self.number.is_some() }
    fn menu_mode(&self) -> bool { self.panel.is_none() && self.menu_open }
    fn navigation(&self) -> &console_ui::panel::Navigation<PanelAction> { &self.navigation }
    fn is_number_field(&self, state: &Rc<RefCell<TextFieldState>>) -> bool { Rc::ptr_eq(state, &self.number_text) }
    fn menu_toggle_action(&self) -> PanelAction { PanelAction::MenuBarToggle }
    fn close_action(&self) -> PanelAction { PanelAction::ClosePanel }
}

pub(crate) use console_ui::widgets::{bar_strip, column, control, field, heading, menu_strip, modal_control, option_button, panes, row_button, scroll_column, section_title, stepper, style, surface, tab_strip, tabbed_box, window, window_box};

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
