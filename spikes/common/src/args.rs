use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Idle,
    Video,
    List,
    Editor,
    Widgets,
    Ui,
}

/// What changes in the `ui` scenario while a page of `--count` widgets of `--kind` stays on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMode {
    /// One counter label in the header changes every frame; the widgets do not (a small change in a big UI).
    Spot,
    /// The text of every widget and the background color change every frame (the whole window changes).
    Full,
    /// Only a progress bar in the header advances (one component in motion).
    Progress,
    /// The page flips every [`SWITCH_PERIOD_SECS`] between buttons and labels; the frame after a flip is the phase
    /// `after_switch` of the recorder, the others `steady`.
    Switch,
}

pub const SWITCH_PERIOD_SECS: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKind {
    Label,
    Button,
    Checkbox,
    TextEdit,
    Slider,
    Combo,
    Progress,
    Switch,
    /// A framed card of eight elements: swatch, title, description, checkbox, button, progress bar.
    Card,
}

impl UiMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spot => "spot",
            Self::Full => "full",
            Self::Progress => "progress",
            Self::Switch => "switch",
        }
    }
}

impl UiKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Button => "button",
            Self::Checkbox => "checkbox",
            Self::TextEdit => "textedit",
            Self::Slider => "slider",
            Self::Combo => "combo",
            Self::Progress => "progress",
            Self::Switch => "switch",
            Self::Card => "card",
        }
    }
}

/// The text a widget shows: `Full` mode puts the frame number in it, the others keep it still.
pub fn widget_text(mode: UiMode, kind: UiKind, index: usize, frame: u64) -> String {
    match mode {
        UiMode::Full => format!("{} {index} f{frame}", kind.name()),
        UiMode::Spot | UiMode::Progress | UiMode::Switch => format!("{} {index}", kind.name()),
    }
}

/// Which page shows at time `t` in `Switch` mode (always 0 in the others) and whether `t` is the first frame of it.
pub fn page_at(mode: UiMode, t: f64) -> usize {
    if mode == UiMode::Switch { (t / SWITCH_PERIOD_SECS) as usize % 2 } else { 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Auto,
    Gpu,
    Cpu,
}

#[derive(Clone, Debug)]
pub struct Args {
    pub scenario: Scenario,
    pub streams: usize,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub rows: usize,
    pub text_bytes: usize,
    pub duration: Duration,
    pub out: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub backend: Backend,
    pub debug_overlay: bool,
    pub ui_mode: UiMode,
    pub ui_kind: UiKind,
    pub count: usize,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            scenario: Scenario::Idle,
            streams: 4,
            width: 1920,
            height: 1080,
            fps: 30,
            rows: 1_000_000,
            text_bytes: 5_000_000,
            duration: Duration::from_secs(10),
            out: None,
            screenshot: None,
            backend: Backend::Auto,
            debug_overlay: false,
            ui_mode: UiMode::Spot,
            ui_kind: UiKind::Button,
            count: 100,
        }
    }
}

impl Args {
    pub fn from_env() -> Result<Self, String> {
        Self::parse(std::env::args().skip(1))
    }

    pub fn parse(it: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut a = Args::default();
        let mut it = it.into_iter();
        while let Some(flag) = it.next() {
            let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
            match flag.as_str() {
                "--scenario" => {
                    a.scenario = match val("--scenario")?.as_str() {
                        "idle" => Scenario::Idle,
                        "video" => Scenario::Video,
                        "list" => Scenario::List,
                        "editor" => Scenario::Editor,
                        "widgets" => Scenario::Widgets,
                        "ui" => Scenario::Ui,
                        other => return Err(format!("unknown scenario {other}")),
                    }
                }
                "--streams" => a.streams = parse(&val("--streams")?)?,
                "--res" => {
                    (a.width, a.height) = match val("--res")?.as_str() {
                        "720" => (1280, 720),
                        "1080" => (1920, 1080),
                        "2160" | "4k" => (3840, 2160),
                        other => return Err(format!("unknown res {other} (720|1080|2160|4k)")),
                    }
                }
                "--fps" => a.fps = parse(&val("--fps")?)?,
                "--rows" => a.rows = parse(&val("--rows")?)?,
                "--text-bytes" => a.text_bytes = parse(&val("--text-bytes")?)?,
                "--duration-secs" => a.duration = Duration::from_secs_f64(parse(&val("--duration-secs")?)?),
                "--out" => a.out = Some(val("--out")?.into()),
                "--screenshot" => a.screenshot = Some(val("--screenshot")?.into()),
                "--backend" => {
                    a.backend = match val("--backend")?.as_str() {
                        "auto" => Backend::Auto,
                        "gpu" => Backend::Gpu,
                        "cpu" => Backend::Cpu,
                        other => return Err(format!("unknown backend {other} (auto|gpu|cpu)")),
                    }
                }
                "--debug-overlay" => a.debug_overlay = true,
                "--mode" => {
                    a.ui_mode = match val("--mode")?.as_str() {
                        "spot" => UiMode::Spot,
                        "full" => UiMode::Full,
                        "progress" => UiMode::Progress,
                        "switch" => UiMode::Switch,
                        other => return Err(format!("unknown mode {other} (spot|full|progress|switch)")),
                    }
                }
                "--kind" => {
                    a.ui_kind = match val("--kind")?.as_str() {
                        "label" => UiKind::Label,
                        "button" => UiKind::Button,
                        "checkbox" => UiKind::Checkbox,
                        "textedit" => UiKind::TextEdit,
                        "slider" => UiKind::Slider,
                        "combo" => UiKind::Combo,
                        "progress" => UiKind::Progress,
                        "switch" => UiKind::Switch,
                        "card" => UiKind::Card,
                        other => return Err(format!("unknown kind {other} (label|button|checkbox|textedit|slider|combo|progress|switch)")),
                    }
                }
                "--count" => a.count = parse(&val("--count")?)?,
                other => return Err(format!("unknown flag {other}")),
            }
        }
        Ok(a)
    }
}

fn parse<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("bad number {s:?}"))
}
