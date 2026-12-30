//! `--film SCRIPT`: films of the application made headless from a script (`zelazo_film`).

use zelazo_app::App;
use zelazo_film::{FilmRequest, Plain, Production};
use zelazo_test::Harness;

use super::{CliError, Common, Mode};

/// What an example says to `--film` when it cannot build its application again for each variant (a camera, a pool).
pub const FILM_NEEDS_REPLAY: &str =
    "--film builds the application anew for every variant, which this example cannot do";

/// Carries out `request` with an application's own production: its variants and its actions.
pub fn film<P: Production>(production: &P, request: &FilmRequest) -> Result<String, CliError> {
    zelazo_film::run(production, request).map_err(CliError::app)
}

/// Carries out `request` for an application that offers only the generic actions, built by `build` at 0 ms.
pub fn film_plain<A: App>(build: impl Fn() -> Harness<A> + Sync, request: &FilmRequest) -> Result<String, CliError> {
    let build = || {
        let mut harness = build();
        crate::preferences::apply_environment(&mut harness);
        harness
    };
    film(&Plain(build), request)
}

impl Common {
    /// The film, the explorer or `--ask`, which run alone: `None` when none was asked for.
    pub(super) fn alone_mode(&self) -> Option<Result<Mode, CliError>> {
        let others = self.gui || self.serve.is_some() || self.png.is_some() || self.control.is_some();
        if let Some(ask) = &self.ask {
            if others || self.film.given() || self.explore.given() {
                return Some(Err(CliError::Usage(
                    "--ask SOCKET|127.0.0.1:PORT METHOD [JSON]... runs alone".to_owned(),
                )));
            }
            return Some(Ok(Mode::Ask(ask.clone())));
        }
        if let Some(path) = &self.session_summary {
            return Some(if others || self.film.given() || self.explore.given() {
                Err(CliError::Usage("--session-summary FILE runs alone".to_owned()))
            } else {
                Ok(Mode::SessionSummary(path.clone()))
            });
        }
        if self.film.given() {
            if others || self.explore.given() {
                return Some(Err(CliError::Usage(
                    "--film runs alone, without --explore, --gui, --png, --stdio, --mcp or --control".to_owned(),
                )));
            }
            return Some(match self.film.script() {
                Ok(_) => Ok(Mode::Film(self.film.clone())),
                Err(message) => Err(CliError::Usage(message)),
            });
        }
        if self.explore.given() {
            if others {
                return Some(Err(CliError::Usage(
                    "--explore runs alone, without --gui, --png, --stdio, --mcp or --control".to_owned(),
                )));
            }
            return Some(Ok(Mode::Explore(self.explore.clone())));
        }
        None
    }
}
