use repose_core::{Color, FontWeight, Modifier, PaddingValues, UnitExt, View};
use repose_ui::{Column, Row, Text, TextStyle, ViewExt};

use crate::theme::{ACCENT, BORDER, TEXT};

const WARNING_BG: Color = Color(21, 22, 16, 204);

fn icon(glyph: &str, size: f32) -> View {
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
