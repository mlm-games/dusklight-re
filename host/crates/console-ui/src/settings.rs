use crate::panel::PanelHost;
use crate::theme::{BORDER, TEXT};
use crate::widgets::{control, panes, row_button, section_title, stepper, tab_strip, window};
use repose_core::{Alignment, Modifier, PaddingValues, UnitExt, View};
use repose_ui::{Box, Column, Text, TextStyle, ViewExt};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
pub enum Disabled {
    None,
    Speedrun,
    NotSpeedrun,
    Mobile,
    TouchOff,
    FreeCameraOff,
    GyroOff,
    RollgoalOff,
    MouseAimOff,
    MouseCameraOff,
    MouseBothOff,
    MinimalHudOn,
    InterpNotCapped,
    InputViewerOff,
    LiveSplit,
}

#[derive(Clone, Copy)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64, step: i64 },
    Percent { min: i64, max: i64, step: i64 },
    Enum(&'static [&'static str]),
    Special(&'static str),
}

pub struct Row {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub disabled: Disabled,
}

pub struct Section {
    pub title: &'static str,
    pub rows: &'static [Row],
}

pub struct Tab {
    pub name: &'static str,
    pub sections: &'static [Section],
}

pub struct Choice<A> {
    pub label: &'static str,
    pub active: bool,
    pub action: A,
}

pub struct Control<A> {
    pub label: String,
    pub press: A,
    pub adjust: Option<[A; 2]>,
    pub modified: bool,
}

pub trait SettingsHost: PanelHost {
    fn get(&self, key: &str) -> Option<Value>;
    fn default_value(&self, _key: &str) -> Option<Value> { None }
    fn initial(&self, _key: &str) -> Option<Value> { self.get(_key) }
    fn tab_count(&self) -> usize;
    fn tab(&self, index: usize) -> &'static Tab;
    fn tab_action(&self, index: usize) -> Self::Action;
    fn first_tab(&self) -> usize { 0 }
    fn row_visible(&self, _row: &Row) -> bool { true }
    fn row_disabled(&self, row: &Row) -> bool;
    fn choice_list(&self, row: &Row) -> Vec<Choice<Self::Action>>;
    fn control_for(&self, row: &Row) -> Control<Self::Action>;
    fn side_pane(&self, row: &Row) -> Vec<View>;
    fn description(&self, _key: &str) -> Option<View> { None }
    fn extra(&self, _row: &Row) -> Option<View> { None }
}

pub fn settings_view<H: SettingsHost>(data: &H, tab_index: usize) -> View {
    let first = data.first_tab();
    let index = tab_index.clamp(first, data.tab_count().saturating_sub(1));
    let tabs = (first..data.tab_count())
        .map(|tab| (data.tab(tab).name, data.tab_action(tab)))
        .collect();
    let strip = tab_strip(data, index - first, tabs);
    data.navigation().clamp_selection();
    let mut left = vec![];
    let mut available = vec![];
    for section in data.tab(index).sections {
        if !section.title.is_empty() {
            left.push(section_title(section.title));
        }
        for row in section.rows.iter().filter(|row| data.row_visible(row)) {
            let props = data.control_for(row);
            let disabled = data.row_disabled(row);
            if !disabled {
                available.push(row);
            }
            left.push(control(data, row.label.into(), props.label, disabled, props.modified, props.press, props.adjust));
        }
    }
    let index = data.navigation().selection().min(available.len().saturating_sub(1));
    let right = available.get(index).map_or_else(Vec::new, |row| data.side_pane(row));
    window(data, strip, panes(data, left, right))
}

pub fn tuner_view<H: SettingsHost>(data: &H, row: &Row) -> View {
    let props = data.control_for(row);
    let [minus, plus] = props.adjust.expect("stepped setting");
    let (width, height) = data.dp_size();
    let compact = height <= 800.;
    let pad = if width <= 768. { 16 } else if compact { 48 } else { 64 };
    let mut items = vec![stepper(data, row.label, props.label, minus, plus)];
    if let Some(description) = data.description(row.key) {
        items.push(description);
    }
    if let Some(extra) = data.extra(row) {
        items.push(extra);
    }
    items.push(Box(Modifier::new().fill_max_width().height(1.dp()).background(BORDER)));
    items.push(row_button("Back".into(), String::new(), false, data, data.close_action()));
    let body = Column(Modifier::new().width(width.min(1216.).dp())
        .gap(if compact { 16.dp() } else { 24.dp() }).padding_values(PaddingValues {
            left: pad.dp(), right: pad.dp(), top: 24.dp(), bottom: 24.dp(),
        })).child(items);
    let gradient = repose_core::LinearGradient::vertical(
        repose_core::Color(0, 0, 0, 0),
        repose_core::Color(21, 22, 16, 242),
    );
    let overlay = Box(Modifier::new().fill_max_width()
        .min_height((height * if compact { 0.38 } else { 0.45 }).dp())
        .content_alignment(Alignment::BottomCenter).background_brush(gradient)
        .alpha(data.navigation().window_alpha())).child(body);
    Box(Modifier::new().fill_max_size().content_alignment(Alignment::BottomCenter)
        .clickable().focusable(false)).child(overlay)
}
