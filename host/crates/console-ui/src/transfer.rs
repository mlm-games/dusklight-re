use crate::panel::PanelHost;
use crate::theme::TEXT;
use crate::widgets::{row_button, section_title};
use console_host::transfer::{Action, Queue, Status::*};
use repose_core::{UnitExt, View};
use repose_ui::{Text, TextStyle};

pub fn queue_rows<H: PanelHost>(
    data: &H,
    rows: &mut Vec<View>,
    queue: &Queue,
    make_action: impl Fn(String, Action) -> H::Action,
) {
    if queue.jobs().is_empty() {
        return;
    }
    rows.push(section_title("Downloads"));
    for job in queue.jobs() {
        let (status, actions): (String, &[_]) = match &job.status {
            Queued => ("Queued".into(), &[Action::Pause, Action::Cancel]),
            Running => (
                format!("{} / {} KiB", job.completed().div_ceil(1024), job.total.div_ceil(1024)),
                &[Action::Pause, Action::Cancel],
            ),
            Paused => ("Paused".into(), &[Action::Resume, Action::Cancel]),
            Installing => ("Installing…".into(), &[]),
            Installed => ("Installed".into(), &[Action::Clear]),
            Failed(message) => (message.clone(), &[Action::Retry, Action::Clear]),
            Canceled => ("Canceled".into(), &[Action::Retry, Action::Clear]),
        };
        rows.push(Text(format!("{} · {status}", job.name)).font_family("Fira Sans").size(16.sp()).color(TEXT));
        for &action in actions {
            rows.push(row_button(format!("{action:?}"), String::new(), false, data, make_action(job.id.clone(), action)));
        }
    }
}
