use crate::form::Form;
use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, ElementId, InputEvent as _, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point, Window, point, px, size,
};
use gpui_base::test_support::{self, ElementSnapshot};
use gpui_component::{Root, Theme};
use gpui_platform::{current_headless_renderer, current_platform};
use std::borrow::Cow;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

struct Ui {
    cx: gpui::HeadlessAppContext,
    window: gpui::WindowHandle<Root>,
}

impl Ui {
    fn new() -> Self {
        let mut cx = gpui::HeadlessAppContext::with_platform(
            current_platform(true).text_system(),
            Arc::new(gpui_kit_assets::Assets),
            current_headless_renderer,
        );
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/NotoSans-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/FiraMono-Medium.ttf").as_slice()),
            ])
            .expect("fonts");
        cx.update(|app| {
            gpui_component::init(app);
            let theme = Theme::global_mut(app);
            theme.font_family = "Noto Sans".into();
            theme.mono_font_family = "Fira Mono".into();
        });
        let window = cx
            .open_window(size(px(480.0), px(320.0)), |w, app| {
                let view = Form::view(w, app);
                app.new(|cx| Root::new(view, w, cx))
            })
            .expect("window");
        let mut ui = Self { cx, window };
        ui.settle();
        ui
    }

    fn handle(&self) -> AnyWindowHandle {
        self.window.into()
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
        let h = self.handle();
        let _ = self.cx.update_window(h, |_, window, cx| {
            let _ = window.draw(cx);
        });
        self.cx.run_until_parked();
    }

    fn snapshots(&mut self) -> Vec<ElementSnapshot> {
        let h = self.handle();
        self.cx.update_window(h, |_, window, _| test_support::snapshots(window)).expect("window")
    }

    fn find(&mut self, id: &str) -> ElementSnapshot {
        let id = ElementId::from(SharedString::from(id.to_string()));
        let h = self.handle();
        self.cx
            .update_window(h, |_, window, _| test_support::find(window, &[], &id))
            .expect("window")
            .unwrap_or_else(|| panic!("no element with id {id:?}"))
    }

    fn texts(&mut self) -> Vec<String> {
        let h = self.handle();
        self.cx
            .update_window(h, |_, window, _| test_support::texts(window).iter().map(|t| t.text().to_string()).collect())
            .expect("window")
    }

    fn click(&mut self, at: Point<Pixels>) {
        let h = self.handle();
        self.cx
            .update_window(h, |_, window: &mut Window, cx: &mut App| {
                let m = Modifiers::default();
                window.dispatch_event(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: m, click_count: 1, first_mouse: false }.to_platform_input(), cx);
                window.dispatch_event(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: m, click_count: 1 }.to_platform_input(), cx);
            })
            .expect("window");
        self.settle();
    }

    fn click_id(&mut self, id: &str) {
        let b: Bounds<Pixels> = self.find(id).bounds();
        self.click(b.center());
    }

    fn type_text(&mut self, text: &str) {
        let h = self.handle();
        for ch in text.chars() {
            let s = ch.to_string();
            let ks = Keystroke { modifiers: Modifiers::default(), key: s.clone(), key_char: Some(s) };
            self.cx.update_window(h, |_, window, cx| window.dispatch_keystroke(ks, cx)).expect("window");
        }
        self.settle();
    }

    fn screenshot(&mut self, path: &PathBuf) {
        let h = self.handle();
        let img = self.cx.capture_screenshot(h).expect("screenshot");
        std::fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
        img.save(path).expect("save png");
    }
}

use gpui::SharedString;

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-out")
}

fn compare(a: &PathBuf, b: &PathBuf) -> f64 {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/compare.sh");
    let out = Command::new("bash").arg(script).arg(a).arg(b).output().expect("compare.sh");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let pct = text.split_whitespace().nth(2).unwrap_or("100%").trim_end_matches('%').parse::<f64>().unwrap_or(100.0);
    eprintln!("compare.sh: {}", text.trim());
    pct
}

#[test]
fn form_headless_screenshot_click_type_tree() {
    let t0 = Instant::now();
    let mut ui = Ui::new();
    eprintln!("setup: {:?}", t0.elapsed());
    let t1 = Instant::now();
    let dir = out_dir();

    let before = dir.join("form_before.png");
    ui.screenshot(&before);
    let again = dir.join("form_before_again.png");
    ui.screenshot(&again);
    assert!(compare(&before, &again) < 0.0001, "same screen must compare equal");

    let tree = ui.snapshots();
    let dump: Vec<String> = tree.iter().map(|e| format!("{:?} path={:?} label={:?} value={:?} bounds={:?}", e.role(), e.path(), e.label(), e.value(), e.bounds())).collect();
    std::fs::write(dir.join("form_tree.txt"), dump.join("\n")).expect("write tree");
    assert!(!dump.is_empty(), "element tree dump is empty");

    let input = tree.iter().find(|e| e.role() == Some(gpui::Role::TextInput)).expect("text input in element tree").bounds();
    ui.click(input.center());
    ui.type_text("Ada");
    ui.click_id("subscribe");
    assert_eq!(ui.find("subscribe").checked(), Some(true));
    ui.click_id("submit");
    let texts = ui.texts();
    assert!(texts.iter().any(|t| t == "Hello Ada (subscribe=true)"), "texts: {texts:?}");

    let after = dir.join("form_after.png");
    ui.screenshot(&after);
    assert!(compare(&before, &after) > 0.1, "after interaction the screenshot must differ");
    eprintln!("test body (warm): {:?}", t1.elapsed());
    let _ = point(px(0.0), px(0.0));
}
