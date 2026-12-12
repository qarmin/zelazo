use iced::widget::Id;
use iced::{Theme, Rectangle};
use iced_test::selector::Candidate;
use iced_test::{Error, simulator};
use spike_iced::form::{Form, FormMsg};
use std::sync::{Arc, Mutex};
use std::path::PathBuf;
use std::process::Command;

fn dump(form: &Form) -> Vec<String> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let mut ui = simulator(form.view());
    let _ = ui.find(|c: Candidate<'_>| -> Option<()> {
        let r = |b: Rectangle| format!("[{:.0},{:.0} {:.0}x{:.0}]", b.x, b.y, b.width, b.height);
        let line = match &c {
            Candidate::Container { id, bounds, .. } => format!("container {id:?} {}", r(*bounds)),
            Candidate::Focusable { id, bounds, .. } => format!("focusable {id:?} {}", r(*bounds)),
            Candidate::Scrollable { id, bounds, .. } => format!("scrollable {id:?} {}", r(*bounds)),
            Candidate::TextInput { id, bounds, state, .. } => format!("text_input {id:?} {} value={:?}", r(*bounds), state.text()),
            Candidate::Text { id, bounds, content, .. } => format!("text {id:?} {} {content:?}", r(*bounds)),
            Candidate::Custom { id, bounds, .. } => format!("custom {id:?} {}", r(*bounds)),
        };
        sink.lock().expect("lock").push(line);
        None
    });
    let out = lines.lock().expect("lock").clone();
    out
}

fn run_messages(form: &mut Form, f: impl FnOnce(&mut iced_test::Simulator<'_, FormMsg>) -> Result<(), Error>) -> Result<(), Error> {
    let mut ui = simulator(form.view());
    f(&mut ui)?;
    let msgs: Vec<FormMsg> = ui.into_messages().collect();
    for m in msgs {
        form.update(m);
    }
    Ok(())
}

#[test]
fn form_headless() -> Result<(), Error> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut form = Form::default();

    // (a) render to PNG (first run writes the golden, later runs compare byte-exactly)
    let empty = simulator(form.view()).snapshot(&Theme::Light)?;
    assert!(empty.matches_image(dir.join("form_empty"))?, "golden mismatch");

    // (c) click + typing located by id / label text
    run_messages(&mut form, |ui| {
        ui.click(Id::new("name"))?;
        ui.typewrite("Ada");
        ui.click("I agree")?;
        ui.click("Submit")?;
        Ok(())
    })?;
    assert_eq!(form.name, "Ada");
    assert!(form.agreed);
    let mut ui = simulator(form.view());
    ui.find("Hello, Ada!")?;
    assert!(ui.find("Hello, Bob!").is_err());

    // (b) compare two PNGs with tools/compare.sh
    let filled = ui.snapshot(&Theme::Light)?;
    assert!(filled.matches_image(dir.join("form_filled"))?, "golden mismatch");
    let renderer = std::env::var("ICED_TEST_BACKEND").unwrap_or_default();
    let png = |n: &str| dir.join(format!("{n}-{}.png", if renderer == "tiny-skia" { "tiny-skia" } else { "wgpu" }));
    let compare = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/compare.sh");
    if png("form_empty").exists() && png("form_filled").exists() {
        let out = Command::new(&compare).arg(png("form_empty")).arg(png("form_filled")).output().expect("compare.sh");
        let line = String::from_utf8_lossy(&out.stdout).to_string();
        println!("compare.sh empty vs filled: {line}");
        let diff: u64 = line.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        assert!(diff > 100, "forms should differ: {line}");
        let same = Command::new(&compare).arg(png("form_empty")).arg(png("form_empty")).output().expect("compare.sh");
        assert!(String::from_utf8_lossy(&same.stdout).starts_with("0 "), "identical images must have 0 diff");
    }

    // (d) element tree dump
    let tree = dump(&form);
    println!("{}", tree.join("\n"));
    assert!(tree.iter().any(|l| l.contains("text_input") && l.contains("\"Ada\"")));
    assert!(tree.iter().any(|l| l.contains("\"Submit\"")));
    Ok(())
}
