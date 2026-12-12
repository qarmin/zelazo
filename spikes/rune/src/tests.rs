use std::path::{Path, PathBuf};
use std::process::Command;

use rune::{App, AppSpec, Env, Key, KeyEvent, Mods, Runtime};

use crate::form::{self, Form};

const SIZE: (f32, f32) = (640.0, 600.0);

fn runtime() -> Runtime<Form> {
    let mut rt = Runtime::new(Form::default(), form::view, SIZE, Env { system_dark: true, scale: 1.0 });
    rt.frame(0.0);
    rt
}

fn settle(rt: &mut Runtime<Form>) {
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
}

fn click(rt: &mut Runtime<Form>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn type_text(rt: &mut Runtime<Form>, s: &str) {
    for c in s.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
        rt.frame(1.0 / 60.0);
    }
}

fn texts(rt: &Runtime<Form>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
    std::fs::create_dir_all(&dir).expect("tmp dir");
    dir.join(name)
}

fn render_png(path: &Path) {
    let spec = AppSpec::new("form", (800.0, 600.0), Form::default, form::view);
    let argv = ["--snap", path.to_str().expect("utf8"), "--scale", "1", "--size", "800x600"].map(String::from);
    App::new(spec).args(argv).run();
}

#[test]
fn click_by_key_changes_state_and_label() {
    let mut rt = runtime();
    assert!(texts(&rt).iter().any(|t| t == "clicks: 0"));
    click(&mut rt, "save");
    click(&mut rt, "save");
    assert_eq!(rt.state.clicks, 2);
    assert!(texts(&rt).iter().any(|t| t == "clicks: 2"), "label follows state: {:?}", texts(&rt));
    click(&mut rt, "agree");
    assert!(rt.state.agree);
}

#[test]
fn typing_reaches_the_focused_text_input() {
    let mut rt = runtime();
    click(&mut rt, "name");
    type_text(&mut rt, "ab");
    assert!(rt.state.name.text.ends_with("Adaab"), "got {:?}", rt.state.name.text);
}

#[test]
fn element_tree_dump_has_roles_and_labels() {
    let mut rt = runtime();
    settle(&mut rt);
    let dump: String = rt
        .elements()
        .iter()
        .filter(|e| e.key.is_some() || e.label.is_some())
        .map(|e| format!("{:<10} key={:<10?} label={:<20?} rect={:?}\n", e.role, e.key, e.label, e.rect.map(|v| v.round())))
        .collect();
    std::fs::write(tmp("form-tree.txt"), &dump).expect("write tree");
    assert!(dump.contains("switch") && dump.contains("slider") && dump.contains("checkbox"), "{dump}");
    let a11y = rt.accessibility_json().to_string();
    assert!(a11y.contains("Wifi"), "accessibility tree names the switch");
}

#[test]
fn headless_png_is_deterministic() {
    let (a, b) = (tmp("form-a.png"), tmp("form-b.png"));
    render_png(&a);
    render_png(&b);
    assert!(a.metadata().expect("png a").len() > 1000);
    let compare = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/compare.sh");
    let out = Command::new("bash").arg(compare).arg(&a).arg(&b).output().expect("compare.sh");
    let line = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(line.starts_with("0 "), "pixels differ between two renders: {line}");
}
