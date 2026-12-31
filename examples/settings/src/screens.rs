use zelazo_app::Runtime;
use zelazo_test::{Harness, HarnessError, Registry, ScreenCase};
use zelazo_theme::Theme;

use crate::app::{Msg, Settings};

pub const WINDOW: (u32, u32) = (720, 480);

type Steps = fn(&mut Harness<Settings>) -> Result<(), HarnessError>;

fn fill_profile(h: &mut Harness<Settings>) -> Result<(), HarnessError> {
    h.type_text("name", "Anna Kowalska")?;
    h.type_text("email", "anna@example.com")?;
    h.click("newsletter")?;
    Ok(())
}

fn press_save(h: &mut Harness<Settings>) -> Result<(), HarnessError> {
    h.click("save")?;
    Ok(())
}

/// Every screen state of the example, with the scripted steps that lead to it from a fresh start.
pub const STATES: [(&str, &str, Steps); 9] = [
    ("profile", "empty", |_| Ok(())),
    ("profile", "filled", fill_profile),
    ("profile", "error", press_save),
    ("profile", "confirm", |h| {
        fill_profile(h)?;
        press_save(h)
    }),
    ("profile", "saving", |h| {
        fill_profile(h)?;
        press_save(h)?;
        h.click("confirm-ok")?;
        h.send(Msg::Progress(0.6));
        Ok(())
    }),
    ("profile", "save_failed", |h| {
        fill_profile(h)?;
        h.send(Msg::SaveFailed);
        Ok(())
    }),
    ("appearance", "default", |h| h.click("nav-appearance").map(|_| ())),
    ("appearance", "light_selected", |h| {
        h.click("nav-appearance")?;
        h.click("theme-1")?;
        Ok(())
    }),
    ("about", "default", |h| h.click("nav-about").map(|_| ())),
];

/// The harness for one state, or `None` when no such state is registered. A step that fails means the example itself is
/// broken, which a test reports.
pub fn state_harness(
    screen: &str,
    state: &str,
    theme: Theme,
    window: (u32, u32),
) -> Result<Option<Harness<Settings>>, HarnessError> {
    let Some((_, _, steps)) = STATES.iter().find(|(s, st, _)| *s == screen && *st == state) else {
        return Ok(None);
    };
    let mut harness = Harness::with_runtime(Runtime::with_inline_executor(Settings::default()))
        .theme(theme)
        .size(window.0, window.1);
    steps(&mut harness)?;
    Ok(Some(harness))
}

pub fn registry() -> Result<Registry, HarnessError> {
    let mut registry = Registry::new();
    for (screen, state, steps) in STATES {
        registry.add(ScreenCase::new(screen, state, move |theme, window| {
            let mut harness = Harness::new(Settings::default()).theme(theme).size(window.0, window.1);
            zelazo_shell::cli::apply_environment(&mut harness);
            steps(&mut harness).expect("the scripted steps of a screen state must succeed");
            harness
        }))?;
    }
    Ok(registry)
}
