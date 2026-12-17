use console_host::abi::HostInput;
use crate::theme::{ACCENT, TEXT, WHITE};
use repose_core::{Alignment, Color, FontWeight, Modifier, PaddingValues, UnitExt, View};
use repose_ui::{Box, Column, Row, Text, TextStyle, ViewExt};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use web_time::{Duration, Instant};

static FRAMES: AtomicU64 = AtomicU64::new(0);
static TIMER: Mutex<(u64, u64)> = Mutex::new((0, 0));
static NOTICES: Mutex<VecDeque<Notice>> = Mutex::new(VecDeque::new());

struct Notice {
    kind: String,
    title: String,
    content: String,
    duration: Duration,
}

pub fn notify(kind: String, title: String, content: String, duration: Duration) {
    let plain = |input: String| {
        if !input.contains(['<', '&']) { return input; }
        scraper::Html::parse_fragment(&input).root_element().text()
            .flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ")
    };
    let notice = Notice { kind, title: plain(title), content: plain(content), duration };
    let mut queue = NOTICES.lock().unwrap();
    if queue.len() >= 64 { queue.pop_front(); }
    queue.push_back(notice);
}

pub fn game_frame() { FRAMES.fetch_add(1, Ordering::Relaxed); }

pub fn update_timer(real: i64, game: i64) {
    *TIMER.lock().unwrap() = (real.max(0) as u64 / 40500, game.max(0) as u64 / 40500);
}

fn time(ms: u64) -> String {
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub struct Hud<'a> {
    pub corner: Option<i64>,
    pub speedrun: bool,
    pub show_rta: bool,
    pub active_mods: &'a [String],
    pub input: Option<(&'a HostInput, Option<glam::Vec3>)>,
    pub show_gyro: bool,
    pub controller_warning: bool,
}

#[derive(Default)]
pub struct Overlay {
    notice: Option<(Notice, Instant)>,
    last: Option<(u64, Instant)>,
    fps: f32,
}

fn circular(size: f32, color: Color, inner: Option<View>) -> View {
    let radius = size * 0.5;
    let boxed = Box(Modifier::new().width(size.dp()).height(size.dp()).clip_rounded(radius.dp()).background(color));
    match inner {
        Some(child) => boxed.child(child),
        None => boxed,
    }
}

fn positioned(left: f32, top: f32, view: View) -> View {
    Box(Modifier::new().absolute().inset(Some(left.dp()), Some(top.dp()), None, None)).child(view)
}

fn input_pad_view(input: &HostInput, gyro: Option<glam::Vec3>, show_gyro: bool) -> View {
    const GRAY: Color = Color(150, 150, 150, 255);
    const WHITE: Color = Color(255, 255, 255, 255);
    const ACTIVE: Color = Color(0, 225, 0, 255);
    let button = |bit: u8| input.buttons & (1u32 << bit) != 0;
    let mut field = vec![];
    let left_x = input.stick_x as f32 / 127.0 * 14.0;
    let left_y = -input.stick_y as f32 / 127.0 * 14.0;
    field.push(positioned(20.0, 30.0, circular(60.0, GRAY, None)));
    field.push(positioned(50.0 + left_x - 14.0, 60.0 + left_y - 14.0, circular(28.0, WHITE, None)));
    let right_x = input.cstick_x as f32 / 127.0 * 10.0;
    let right_y = -input.cstick_y as f32 / 127.0 * 10.0;
    field.push(positioned(160.0, 70.0, circular(40.0, GRAY, None)));
    field.push(positioned(180.0 + right_x - 7.0, 90.0 + right_y - 7.0, circular(14.0, Color(255, 219, 109, 255), None)));
    let dpad_color = |bit: u8| if button(bit) { WHITE } else { GRAY };
    field.push(positioned(92.0, 62.0, Box(Modifier::new().width(16.dp()).height(36.dp()).background(dpad_color(8)))));
    field.push(positioned(92.0, 98.0, Box(Modifier::new().width(16.dp()).height(36.dp()).background(dpad_color(9)))));
    field.push(positioned(80.0, 88.0, Box(Modifier::new().width(40.dp()).height(16.dp()).background(dpad_color(10)))));
    field.push(positioned(108.0, 88.0, Box(Modifier::new().width(16.dp()).height(16.dp()).background(dpad_color(11)))));
    let trigger = |value: u8, left: f32, top: f32| {
        let fill = (value as f32 / 255.0).clamp(0.0, 1.0) * 56.0;
        Box(Modifier::new().absolute().inset(Some(left.dp()), Some(top.dp()), None, None).width(56.dp()).height(8.dp())
            .background(Color(60, 60, 60, 255)))
            .child(Box(Modifier::new().width(fill.max(0.1).dp()).height(8.dp()).background(WHITE)))
    };
    field.push(trigger(input.trigger_l, 22.0, 8.0));
    field.push(trigger(input.trigger_r, 202.0, 8.0));
    field.push(positioned(150.0, 44.0, circular(12.0, if button(7) { ACTIVE } else { GRAY }, None)));
    field.push(positioned(228.0, 32.0, circular(32.0, if button(0) { Color(0, 190, 110, 255) } else { GRAY }, None)));
    field.push(positioned(202.0, 56.0, circular(16.0, if button(1) { Color(220, 60, 60, 255) } else { GRAY }, None)));
    field.push(positioned(248.0, 38.0, Box(Modifier::new().width(14.dp()).height(24.dp()).clip_rounded(5.dp()).background(if button(2) { Color(80, 150, 255, 255) } else { GRAY }))));
    field.push(positioned(238.0, 20.0, Box(Modifier::new().width(30.dp()).height(14.dp()).clip_rounded(4.dp()).background(if button(3) { Color(175, 115, 235, 255) } else { GRAY }))));
    field.push(positioned(234.0, 0.0, Box(Modifier::new().width(28.dp()).height(8.dp()).clip_rounded(3.dp()).background(if button(6) { Color(180, 120, 255, 255) } else { Color(60, 60, 60, 255) }))));
    let mut items = vec![Box(Modifier::new().width(296.dp()).height(150.dp())).child(field)];
    if show_gyro {
        let gyro = gyro.unwrap_or(glam::Vec3::ZERO);
        items.push(Text("Gyro".to_string()).font_family("Fira Sans").size(15.sp()).color(TEXT));
        for (label, value) in [("X", gyro.x), ("Y", gyro.y), ("Z", gyro.z)] {
            let width = (value.abs() / 4.0).clamp(0.0, 1.0) * 220.0;
            items.push(Row(Modifier::new().gap(8.dp()).align_items(repose_core::AlignItems::CENTER)).child(vec![
                Text(format!("{label} {value:+.3}")).font_family("Noto Mono").size(13.sp()).color(WHITE),
                Box(Modifier::new().width(228.dp()).height(8.dp()).clip_rounded(3.dp()).background(Color(60, 60, 60, 255)))
                    .child(Box(Modifier::new().width(width.max(0.1).dp()).height(8.dp()).clip_rounded(3.dp()).background(ACTIVE))),
            ]));
        }
    }
    Column(Modifier::new().width(320.dp()).gap(6.dp()).padding(12.dp()).clip_rounded(7.dp())
        .background(Color(21, 22, 16, 166)).border(1.dp(), Color(146, 135, 91, 255), 7.dp())).child(items)
}

impl Overlay {
    pub fn update(&mut self) {
        let now = Instant::now();
        let count = FRAMES.load(Ordering::Relaxed);
        let (prev, since) = *self.last.get_or_insert((count, now));
        let elapsed = now - since;
        if elapsed >= Duration::from_millis(500) {
            self.fps = count.wrapping_sub(prev) as f32 / elapsed.as_secs_f32();
            self.last = Some((count, now));
        }
        if self.notice.as_ref().is_some_and(|(notice, start)| now - *start > notice.duration.saturating_add(Duration::from_millis(200))) {
            self.notice = None;
        }
        if self.notice.is_none() {
            self.notice = NOTICES.lock().unwrap().pop_front().map(|notice| (notice, now));
        }
    }

    pub fn views(&self, width: f32, height: f32, hud: &Hud<'_>) -> Vec<View> {
        let mut views = Vec::new();
        let surface = Color(21, 22, 16, 204);
        let border = Color(146, 135, 91, 255);
        if let Some(corner) = hud.corner {
            let align = match corner {
                1 => Alignment::TopEnd,
                2 => Alignment::BottomStart,
                3 => Alignment::BottomEnd,
                _ => Alignment::TopStart,
            };
            let fps = Box(Modifier::new().clip_rounded(7.dp()).background(surface)
                .border(1.dp(), border, 7.dp()).padding(9.dp()))
                .child(Text(format!("{:.0} FPS", self.fps)).font_family("Fira Sans")
                    .font_weight(FontWeight::BOLD).size(22.sp()).color(TEXT).single_line());
            views.push(Box(Modifier::new().fill_max_size().padding(12.dp()).content_alignment(align)).child(fps));
        }
        if hud.speedrun {
            let (real, game) = *TIMER.lock().unwrap();
            let text = if hud.show_rta { format!("RTA  {}\nIGT  {}", time(real), time(game)) }
                else { format!("IGT  {}", time(game)) };
            let timer = Box(Modifier::new().background(Color(0, 0, 0, 166)).padding(4.dp()))
                .child(Text(text).font_family("Noto Mono").size(16.sp()).color(WHITE));
            views.push(Box(Modifier::new().fill_max_size().content_alignment(Alignment::BottomEnd)).child(timer));
            if !hud.active_mods.is_empty() {
                let mut names = String::from("Enabled Mods:");
                for name in hud.active_mods {
                    names.push_str("\n• ");
                    names.push_str(name);
                }
                let mods = Box(Modifier::new().max_width((width - 24.).clamp(1., 360.).dp()).padding(9.dp())
                    .clip_rounded(7.dp()).background(surface).border(1.dp(), border, 7.dp()))
                    .child(Text(names).font_family("Fira Sans").size(16.sp()).color(TEXT));
                views.push(Box(Modifier::new().fill_max_size().padding_values(PaddingValues {
                    left: 12.dp(), right: 0.dp(), top: 220.dp(), bottom: 0.dp(),
                }).content_alignment(Alignment::TopStart)).child(mods));
            }
        }
        if let Some((input, gyro)) = hud.input {
            views.push(Box(Modifier::new().fill_max_size().padding(16.dp()).content_alignment(Alignment::TopStart))
                .child(input_pad_view(input, gyro, hud.show_gyro)));
        }
        if hud.controller_warning {
            let warning = crate::widgets::controller_warning();
            views.push(Box(Modifier::new().fill_max_size().padding(24.dp()).content_alignment(Alignment::BottomCenter)).child(warning));
        }
        if let Some((notice, start)) = &self.notice {
            let elapsed = start.elapsed().as_secs_f32();
            let t = (elapsed.min(notice.duration.as_secs_f32() + 0.2 - elapsed) * 5.).clamp(0., 1.);
            let t = if t < 0.5 { 4. * t.powi(3) } else { 1. - 4. * (1. - t).powi(3) };
            let accent = matches!(notice.kind.as_str(), "achievement" | "warning" | "controller-warning");
            let mut items = vec![Text(notice.title.to_uppercase()).font_family("Fira Sans Condensed")
                .font_weight(FontWeight::BOLD).size(22.sp()).color(if accent { ACCENT } else { TEXT })];
            if !notice.content.is_empty() {
                items.push(Text(notice.content.clone()).font_family("Fira Sans").size(18.sp()).color(TEXT));
            }
            let margin = if height <= 640. { 20. } else { 40. };
            let card = Column(Modifier::new().max_width((width - 2. * margin).clamp(1., 480.).dp())
                .clip_rounded(14.dp()).background(surface).border(1.dp(), if accent { ACCENT } else { border }, 14.dp())
                .padding(18.dp()).gap(8.dp()).alpha(t).scale(0.9 + 0.1*t).transform_origin(0.5, 0.5))
                .child(items);
            views.push(Box(Modifier::new().fill_max_size().padding(margin.dp()).content_alignment(Alignment::TopEnd)).child(card));
        }
        views
    }
}
