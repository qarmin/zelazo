//! `films` v1: videos shown for information, one player each, grouped by the script they came from. Nothing is
//! compared and nothing is computed, so a film is not tied to a revision and no two films play in step.

use std::path::Path;

use maud::{Html, html};
use serde::{Deserialize, Serialize};

use super::Prepared;
use crate::{error::AppError, names::safe_relative_path};

const VIDEO_EXTENSIONS: [&str; 2] = ["mp4", "webm"];
const MAX_TEXT_CHARS: usize = 300;
const RESULTS_FORMAT: u32 = 1;
const STYLE: &str = "\
.films h2 { margin: 24px 0 8px; }\
.films .row { display: flex; flex-wrap: wrap; gap: 20px; }\
.films figure { margin: 0; max-width: 560px; }\
.films video { width: 100%; background: #000; border-radius: 6px; }\
.films figcaption { margin-top: 4px; }\
.films .note { opacity: .7; }";
/// Starting one film pauses the others: they are looked at one by one.
const SCRIPT: &str = "\
const videos = [...document.querySelectorAll('.films video')];\
for (const video of videos) {\
    video.addEventListener('play', () => videos.filter((other) => other !== video).forEach((other) => other.pause()));\
}";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecV1 {
    pub films: Vec<FilmV1>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilmV1 {
    /// The script the film was made from (the stem of its TOML file); films of one script are shown together.
    pub script: String,
    /// The variant of the application in the film, when the script has several.
    pub variant: Option<String>,
    /// A video file of the upload (`mp4` or `webm`), a path relative to it.
    pub file: String,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Results {
    format: u32,
}

fn bad(message: String) -> AppError {
    AppError::BadRequest(message)
}

fn check_text(kind: &str, text: &str) -> Result<(), AppError> {
    if text.trim().is_empty() || text.chars().count() > MAX_TEXT_CHARS {
        return Err(bad(format!("{kind} must be 1-{MAX_TEXT_CHARS} characters")));
    }
    Ok(())
}

pub fn validate(spec: &SpecV1, files_dir: &Path) -> Result<(), AppError> {
    if spec.films.is_empty() {
        return Err(bad("the films template needs at least one film".to_owned()));
    }
    for film in &spec.films {
        check_text("script", &film.script)?;
        if let Some(variant) = &film.variant {
            check_text("variant", variant)?;
        }
        if let Some(note) = &film.note {
            check_text("note", note)?;
        }
        let path = safe_relative_path(&film.file)?;
        let video = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                VIDEO_EXTENSIONS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(extension))
            });
        if !video {
            return Err(bad(format!("film file {:?} must be an mp4 or webm file", film.file)));
        }
        if !files_dir.join(&path).is_file() {
            return Err(bad(format!("film file {:?} is not in the upload", film.file)));
        }
    }
    Ok(())
}

pub fn prepare(spec: &SpecV1, files_dir: &Path) -> Result<Prepared, AppError> {
    validate(spec, files_dir)?;
    let scripts = groups(spec).len();
    let results = serde_json::to_vec(&Results { format: RESULTS_FORMAT }).map_err(|error| bad(error.to_string()))?;
    Ok(Prepared {
        headline: super::Headline {
            total: spec.films.len(),
            ..super::Headline::default()
        },
        results,
        title: "Films".to_owned(),
        summary: format!("{} films of {scripts} scripts", spec.films.len()),
        thumbnail: None,
    })
}

pub fn results_are_current(results: &[u8]) -> bool {
    serde_json::from_slice::<Results>(results).is_ok_and(|results| results.format == RESULTS_FORMAT)
}

/// The films by script, in the order the scripts first appear.
fn groups(spec: &SpecV1) -> Vec<(&str, Vec<&FilmV1>)> {
    let mut groups: Vec<(&str, Vec<&FilmV1>)> = Vec::new();
    for film in &spec.films {
        match groups.iter_mut().find(|(script, _)| *script == film.script) {
            Some((_, films)) => films.push(film),
            None => groups.push((&film.script, vec![film])),
        }
    }
    groups
}

pub fn render(spec: &SpecV1) -> Html {
    html! {
        style { (Html::from_already_escaped_const(STYLE)) }
        div class="films" {
            @for (script, films) in groups(spec) {
                h2 { (script) }
                div class="row" {
                    @for film in films {
                        figure {
                            video controls preload="metadata" src=(film.file) {}
                            figcaption {
                                (film.variant.as_deref().unwrap_or("film"))
                                @if let Some(note) = &film.note { " " span class="note" { (note) } }
                            }
                        }
                    }
                }
            }
            p class="links" { a href="?files" { "Browse the uploaded files" } }
        }
        script { (Html::from_already_escaped_const(SCRIPT)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(json: &str) -> SpecV1 {
        serde_json::from_str(json).expect("a spec")
    }

    #[test]
    fn films_are_grouped_by_script_in_order_of_appearance() {
        let spec = spec(
            r#"{"films": [
                {"script": "b", "variant": "v1", "file": "b/v1.mp4"},
                {"script": "a", "file": "a.mp4"},
                {"script": "b", "variant": "v2", "file": "b/v2.mp4"}
            ]}"#,
        );
        let grouped: Vec<(&str, usize)> = groups(&spec)
            .into_iter()
            .map(|(script, films)| (script, films.len()))
            .collect();
        assert_eq!(grouped, [("b", 2), ("a", 1)]);
        let page = render(&spec).into_string();
        assert!(
            page.contains("<h2>b</h2>") && page.contains("src=\"b/v2.mp4\"") && page.contains("v1"),
            "{page}"
        );
        assert!(page.find("<h2>b</h2>") < page.find("<h2>a</h2>"));
    }

    #[test]
    fn a_film_must_be_a_video_file_inside_the_upload() {
        let dir = std::env::temp_dir().join(format!("data_storer_films_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join("ok.mp4"), b"x").expect("a file");
        std::fs::write(dir.join("page.html"), b"x").expect("a file");
        let check = |file: &str| {
            validate(
                &spec(&format!(r#"{{"films": [{{"script": "s", "file": "{file}"}}]}}"#)),
                &dir,
            )
        };
        check("ok.mp4").unwrap();
        assert!(check("missing.mp4").is_err(), "not in the upload");
        assert!(check("page.html").is_err(), "not a video");
        assert!(check("../ok.mp4").is_err(), "outside the upload");
        assert!(validate(&spec(r#"{"films": []}"#), &dir).is_err(), "no films");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        serde_json::from_str::<SpecV1>(r#"{"films": [{"script": "s", "file": "a.mp4", "extra": 1}]}"#).unwrap_err();
    }
}
