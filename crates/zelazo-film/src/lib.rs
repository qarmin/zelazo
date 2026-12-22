//! Films of an application: a TOML script says what happens to it and when, every variant of it is driven through
//! the same steps on the deterministic clock of `zelazo_test`, and the frames go to MP4 files through `ffmpeg`, side
//! by side or one film per variant. What a film is for: showing how a screen behaves (an animation, a sequence of
//! states, several designs of one thing) to someone who will not run the application. See `docs/FILMS.md`.

mod compose;
mod encode;
mod pointer;
mod request;
mod run;
mod script;
mod shoot;

pub use request::{FilmFlag, FilmRequest, FilmTask};
pub use run::{check, frames, render, run};
pub use script::{Action, Crop, Film, Generic, Layout, MAIN_VARIANT, SCRIPT_FORMAT, Script, Step, Variant};
use serde::de::DeserializeOwned;
use zelazo_app::App;
use zelazo_test::Harness;

#[derive(Debug, thiserror::Error)]
pub enum FilmError {
    #[error("cannot read {0}: {1}")]
    Read(std::path::PathBuf, std::io::Error),
    #[error("script: {0}")]
    Script(String),
    #[error("step {}: {message}", index + 1)]
    Step { index: usize, message: String },
    #[error("variant {variant:?}: {message}")]
    Variant { variant: String, message: String },
    #[error("film {film}: {message}")]
    Film { film: String, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("cannot render: {0}")]
    Render(String),
    #[error("ffmpeg: {0}")]
    Encoder(String),
}

/// What makes films of one application: builds it for each variant of a script and carries out the actions of its
/// own. Each variant is shot on its own thread, so the production is shared between them; what one variant needs
/// besides its harness (the fake services its actions change) is its `Stage`, made and used on that thread.
pub trait Production: Sync {
    type App: App;
    /// What `setup` of a `[[variant]]` holds: which version of the screen to build.
    type Variant: DeserializeOwned + Sync;
    /// The steps the application adds to the generic ones, told apart by `action`: serde's internally tagged enum,
    /// `#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]`.
    type Action: DeserializeOwned + Sync;
    type Stage;

    /// The application of a variant at 0 ms, sized as it wants to be filmed unless the script sets `size`.
    fn harness(&self, variant: Option<&Self::Variant>) -> Result<(Harness<Self::App>, Self::Stage), String>;

    fn act(
        &self,
        harness: &mut Harness<Self::App>,
        stage: &mut Self::Stage,
        action: &Self::Action,
    ) -> Result<(), String>;
}

/// A script that names no variant of its own and no action of the application's: what the scripts of an application
/// without a production of its own can use.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub enum Nothing {}

/// The production of an application that offers only the generic actions and no variants.
pub struct Plain<F>(pub F);

impl<A: App, F: Fn() -> Harness<A> + Sync> Production for Plain<F> {
    type App = A;
    type Variant = Nothing;
    type Action = Nothing;
    type Stage = ();

    fn harness(&self, _: Option<&Nothing>) -> Result<(Harness<A>, ()), String> {
        Ok(((self.0)(), ()))
    }

    fn act(&self, _: &mut Harness<A>, (): &mut (), action: &Nothing) -> Result<(), String> {
        Err(format!("{action:?} is no action"))
    }
}
