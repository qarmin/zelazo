mod curves;
pub mod films;
pub mod image_comparison;

use std::{io::ErrorKind, path::Path};

use maud::Markup;
use serde::{Deserialize, Deserializer, de::Error as _};
use tokio::fs;

use crate::{
    error::{AppError, IoContext},
    manifest::read_manifest,
    pages::template_page,
    storage::Storage,
};

pub const RESULTS_FILE: &str = "template_results.json";

// A published (name, version) never changes incompatibly: a breaking change is a new version next to the old one.
#[derive(Debug)]
pub enum Template {
    ImageComparisonV1(image_comparison::SpecV1),
    FilmsV1(films::SpecV1),
}

/// The numbers a caller wants without opening the page: how many screens fell into each status in the default view.
#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct Headline {
    pub total: usize,
    pub changed: usize,
    pub similar: usize,
    pub resized: usize,
    pub added: usize,
    pub removed: usize,
    pub failed: usize,
    pub max_percent: Option<f64>,
}

pub struct Prepared {
    pub headline: Headline,
    pub results: Vec<u8>,
    pub title: String,
    pub summary: String,
    pub thumbnail: Option<String>,
}

impl Template {
    pub fn prepare(&self, files_dir: &Path) -> Result<Prepared, AppError> {
        match self {
            Self::ImageComparisonV1(spec) => image_comparison::prepare(spec, files_dir),
            Self::FilmsV1(spec) => films::prepare(spec, files_dir),
        }
    }

    pub fn results_are_current(&self, results: &[u8]) -> bool {
        match self {
            Self::ImageComparisonV1(spec) => image_comparison::results_are_current(spec, results),
            Self::FilmsV1(_) => films::results_are_current(results),
        }
    }

    pub fn render(&self, results: &[u8]) -> Result<Markup, AppError> {
        match self {
            Self::ImageComparisonV1(spec) => image_comparison::render(spec, results),
            Self::FilmsV1(spec) => Ok(films::render(spec)),
        }
    }
}

impl<'de> Deserialize<'de> for Template {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Tagged {
            name: String,
            version: u32,
            #[serde(flatten)]
            data: serde_json::Map<String, serde_json::Value>,
        }
        let tagged = Tagged::deserialize(deserializer)?;
        let data = serde_json::Value::Object(tagged.data);
        match (tagged.name.as_str(), tagged.version) {
            ("image-comparison", 1) => serde_json::from_value(data)
                .map(Self::ImageComparisonV1)
                .map_err(D::Error::custom),
            ("films", 1) => serde_json::from_value(data)
                .map(Self::FilmsV1)
                .map_err(D::Error::custom),
            (name, version) => Err(D::Error::custom(format!(
                "unknown template {name:?} version {version}, supported: image-comparison 1, films 1"
            ))),
        }
    }
}

pub async fn render_upload(storage: &Storage, project: &str, id: &str) -> Result<Option<Markup>, AppError> {
    render_in(
        &storage.files_dir(project, id),
        &storage.upload_dir(project, id),
        project,
        id,
    )
    .await
}

/// The page of the template of the content in `files_dir`, whose computed results are kept in `base_dir`.
pub async fn render_in(files_dir: &Path, base_dir: &Path, project: &str, id: &str) -> Result<Option<Markup>, AppError> {
    let files_dir = files_dir.to_path_buf();
    let Some(template) = read_manifest(&files_dir).await?.and_then(|manifest| manifest.template) else {
        return Ok(None);
    };
    let results_path = base_dir.join(RESULTS_FILE);
    let mut results = match fs::read(&results_path).await {
        Ok(results) => results,
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error).at(&results_path),
    };
    let template = if template.results_are_current(&results) {
        template
    } else {
        log::info!("computing the template results of {project}/{id} again for the current format");
        let (template, prepared) = tokio::task::spawn_blocking(move || {
            let prepared = template.prepare(&files_dir);
            (template, prepared)
        })
        .await
        .map_err(|error| AppError::BadRequest(format!("template processing failed: {error}")))?;
        results = prepared?.results;
        let fresh = results_path.with_extension("json.new");
        fs::write(&fresh, &results).await.at(&fresh)?;
        fs::rename(&fresh, &results_path).await.at(&results_path)?;
        template
    };
    Ok(Some(template_page(project, id, &template.render(&results)?)))
}
