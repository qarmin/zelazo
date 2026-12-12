use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use eframe::egui::{self, accesskit::Role};
use std::process::Command;
use std::time::Instant;

#[derive(Default)]
struct Form {
    name: String,
    agree: bool,
    greeting: String,
}

fn form(ui: &mut egui::Ui, s: &mut Form) {
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("your name"));
    });
    ui.checkbox(&mut s.agree, "I agree");
    if ui.button("Greet").clicked() {
        s.greeting = format!("Hello {}{}", s.name, if s.agree { "!" } else { "." });
    }
    ui.label(&s.greeting);
}

fn harness() -> Harness<'static, Form> {
    Harness::builder().wgpu().with_size([260.0, 110.0]).build_ui_state(form, Form::default())
}

fn dump(node: &egui_kittest::Node<'_>, depth: usize, out: &mut String) {
    let n = node.accesskit_node();
    let b = n.raw_bounds().map(|r| format!(" [{:.0},{:.0} {:.0}x{:.0}]", r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0)).unwrap_or_default();
    out.push_str(&format!("{}{:?} label={:?} value={:?} toggled={:?}{b}\n", "  ".repeat(depth), n.role(), n.label(), n.value(), n.toggled()));
    for c in node.children() {
        dump(&c, depth + 1, out);
    }
}

fn png_diff(a: &str, b: &str) -> String {
    let out = Command::new("bash").args(["../tools/compare.sh", a, b]).output().expect("compare.sh");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn form_click_type_assert_render_dump() {
    let t = Instant::now();
    let mut h = harness();
    h.run();

    let before = h.render().expect("render (wgpu/lavapipe)");
    std::fs::create_dir_all("tmp").unwrap();
    before.save("tmp/form_before.png").unwrap();

    h.get_by_role(Role::TextInput).click();
    h.get_by_role(Role::TextInput).type_text("Ala");
    h.run();
    h.get_by_label("I agree").click();
    h.get_by_role_and_label(Role::Button, "Greet").click();
    h.run();
    assert_eq!(h.state().name, "Ala");
    assert!(h.state().agree);
    assert_eq!(h.state().greeting, "Hello Ala!");
    assert!(h.query_by_label("Hello Ala!").is_some(), "result label is in the accessibility tree");

    let mut tree = String::new();
    dump(&h.root(), 0, &mut tree);
    std::fs::write("tmp/form_tree.txt", &tree).unwrap();
    assert!(tree.contains("label=Some(\"Greet\")") && tree.contains("TextInput"), "{tree}");

    let after = h.render().expect("render");
    after.save("tmp/form_after.png").unwrap();
    let same = png_diff("tmp/form_before.png", "tmp/form_before.png");
    let changed = png_diff("tmp/form_before.png", "tmp/form_after.png");
    println!("compare.sh same: {same}; changed: {changed}");
    assert!(same.starts_with("0 "), "{same}");
    assert!(!changed.starts_with("0 "), "{changed}");

    h.snapshot("form_after");
    println!("whole test: {:?}", t.elapsed());
}

#[test]
fn checkbox_toggle_without_rendering() {
    let mut h = Harness::new_ui_state(form, Form::default());
    h.run();
    h.get_by_label("I agree").click();
    h.run();
    assert!(h.state().agree);
}
