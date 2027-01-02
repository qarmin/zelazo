use super::*;

fn results<Msg: Send + 'static>(task: Task<Msg>) -> Vec<Msg> {
    task.into_parts().0.into_iter().map(|job| job()).collect()
}

#[test]
fn none_run_and_batch_count_their_jobs() {
    assert!(Task::<u8>::none().is_none());
    assert_eq!(Task::run(|| 1).len(), 1);
    let batch = Task::batch([
        Task::run(|| 1),
        Task::none(),
        Task::batch([Task::run(|| 2), Task::run(|| 3)]),
    ]);
    assert_eq!(results(batch), [1, 2, 3]);
}

#[test]
fn clipboard_effects_survive_batch_and_map() {
    let task = Task::batch([
        Task::copy_to_clipboard("copied"),
        Task::read_clipboard(|text| text.map_or(0, |text| text.len())),
        Task::after(std::time::Duration::from_millis(5), 21),
        Task::type_text("ab"),
        Task::timer("snack", std::time::Duration::from_millis(7), 1),
        Task::pause_timer("snack"),
        Task::set_title("Home"),
        Task::set_primary_selection("word"),
        Task::read_primary_selection(|text| text.map_or(4, |text| text.len())),
        Task::copy_files_to_clipboard(["/a", "/b"]),
        Task::copy_data_to_clipboard([crate::ClipboardData::html("<b>a</b>"), crate::ClipboardData::text("a")]),
        Task::read_clipboard_files(|clipboard| clipboard.files.len()),
        Task::read_clipboard_data(["image/png"], |data| data.map_or(0, |data| data.bytes.len())),
        Task::window(crate::WindowRequest::ToggleMaximize),
        Task::keep_view(),
        Task::cancel("load"),
        Task::start_file_drag(["/a"], [crate::DragAction::Move], |outcome| {
            usize::from(outcome == crate::DragOutcome::Dropped(crate::DragAction::Move))
        }),
    ])
    .map(|length| length * 2);
    assert!(!task.is_none());
    assert_eq!(task.len(), 0);
    let (_, effects) = task.into_parts();
    let seen: Vec<String> = effects
        .into_iter()
        .map(|effect| match effect {
            Effect::CopyToClipboard(text) => text,
            Effect::ReadClipboard(answer) => answer(Some("abc".to_owned())).to_string(),
            Effect::SetPrimarySelection(text) => format!("primary {text}"),
            Effect::ReadPrimarySelection(answer) => format!("primary {}", answer(None)),
            Effect::After { delay_ms, msg, name } => format!("{msg} after {delay_ms} {name:?}"),
            Effect::Timer(name, control) => format!("{control:?} {name}"),
            Effect::SetTheme(theme) => theme.pick(None, false).name.clone(),
            Effect::Typed(typed) => format!("{typed:?}"),
            Effect::WindowPicture(_) => "picture".to_owned(),
            Effect::SetTitle(title) => format!("title {title}"),
            Effect::Quit => "quit".to_owned(),
            Effect::CopyFilesToClipboard(clipboard) => format!("files {}", clipboard.files.len()),
            Effect::CopyDataToClipboard(formats) => format!("formats {}", formats.len()),
            Effect::ReadClipboardFiles(answer) => answer(crate::ClipboardFiles::new(
                vec!["/x".into()],
                crate::ClipboardAction::Copy,
            ))
            .to_string(),
            Effect::ReadClipboardData(wanted, answer) => format!(
                "{wanted:?} {}",
                answer(Some(crate::ClipboardData {
                    mime: "image/png".to_owned(),
                    bytes: vec![1, 2, 3],
                }))
            ),
            Effect::Stream(_) => "stream".to_owned(),
            Effect::SetZoom(factor) => format!("zoom {factor}"),
            Effect::Window(request) => format!("window {request:?}"),
            Effect::Notify { title, .. } => format!("notify {title}"),
            Effect::PlaySound(sound) => format!("sound {sound:?}"),
            Effect::Haptic(haptic) => format!("haptic {haptic:?}"),
            Effect::ShareText(text) => format!("share {text}"),
            Effect::OpenUrl(url) => format!("open {url}"),
            Effect::KeepView => "keep view".to_owned(),
            Effect::Named(name, task) => format!("{name}: {:?}", results(*task)),
            Effect::Cancel(name) => format!("cancel {name}"),
            Effect::StartFileDrag(drag, answer) => format!(
                "drag {} {}",
                drag.files.len(),
                answer(crate::DragOutcome::Dropped(crate::DragAction::Move))
            ),
        })
        .collect();
    assert_eq!(
        seen,
        [
            "copied",
            "6",
            "42 after 5 None",
            "Text(\"ab\")",
            "2 after 7 Some(TaskName(\"snack\"))",
            "Pause snack",
            "title Home",
            "primary word",
            "primary 8",
            "files 2",
            "formats 2",
            "2",
            "[\"image/png\"] 6",
            "window ToggleMaximize",
            "keep view",
            "cancel load",
            "drag 1 2"
        ]
    );
}

#[test]
fn map_changes_the_message_type_of_every_job() {
    let mapped = Task::batch([Task::run(|| 1), Task::run(|| 2)]).map(|n| format!("n{n}"));
    assert_eq!(results(mapped), ["n1", "n2"]);
}

#[test]
fn map_reaches_into_a_named_task_and_its_jobs_are_counted() {
    let mapped = Task::batch([Task::run(|| 1), Task::run(|| 2).named("search")]).map(|n| n * 10);
    assert_eq!(mapped.len(), 2);
    let (_, effects) = mapped.into_parts();
    let Some(Effect::Named(name, task)) = effects.into_iter().next() else {
        panic!("the name was lost");
    };
    assert_eq!((name.as_str(), results(*task)), ("search", vec![20]));
}
