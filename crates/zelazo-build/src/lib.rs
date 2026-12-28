//! For the build script of an application: the icon and the version information inside its Windows executable.
//!
//! The resources are written as a COFF object that every linker takes, so neither `rc.exe` nor `windres` is needed and a
//! build from Linux works the same. A window without `WindowOptions::icon` shows the icon found here.
//!
//! ```no_run
//! // build.rs
//! zelazo_build::WindowsResources::from_cargo()
//!     .icon("assets/icon.svg")
//!     .embed()
//!     .expect("the resources of the executable");
//! ```

mod coff;
mod ico;
#[cfg(feature = "svg")]
mod svg;
mod version;

use std::path::{Path, PathBuf};

use coff::{Resource, ResourceType};
pub use ico::IcoError;
use version::VersionInfo;

/// The ordinal of the icon group. `zelazo-shell` looks for the same number (`exe_icon.rs`).
pub const ICON_RESOURCE_ID: u16 = 1;

const OBJECT_FILE: &str = "zelazo_resources.o";
const MANIFEST: &[u8] = include_bytes!("app.manifest");
/// `CREATEPROCESS_MANIFEST_RESOURCE_ID`: the manifest of a program, not of a library.
const MANIFEST_ID: u16 = 1;

#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    #[error("{} cannot be read: {source}", path.display())]
    Read { path: PathBuf, source: std::io::Error },
    #[error("{} cannot be written: {source}", path.display())]
    Write { path: PathBuf, source: std::io::Error },
    #[error("{}: {source}", path.display())]
    Icon { path: PathBuf, source: IcoError },
    #[error("{}: {reason}", path.display())]
    Svg { path: PathBuf, reason: String },
    #[error("{} is an SVG file: turn on the feature `svg` of zelazo-build or give an .ico file", path.display())]
    SvgNotBuilt { path: PathBuf },
    #[error("cargo sets no {0}: call this from a build script")]
    NotABuildScript(&'static str),
    #[error("resources for the architecture {0} are not supported")]
    Architecture(String),
}

/// What Explorer, the taskbar and the Task Manager show of an executable.
#[derive(Clone, Debug, Default)]
pub struct WindowsResources {
    icon: Option<PathBuf>,
    version: VersionInfo,
    no_manifest: bool,
}

impl WindowsResources {
    /// The version, description, name and authors of the package being built.
    pub fn from_cargo() -> Self {
        let package = |name: &str| std::env::var(name).unwrap_or_default();
        let name = package("CARGO_PKG_NAME");
        let description = package("CARGO_PKG_DESCRIPTION");
        Self {
            icon: None,
            version: VersionInfo {
                version: package("CARGO_PKG_VERSION"),
                description: if description.is_empty() {
                    name.clone()
                } else {
                    description
                },
                company: package("CARGO_PKG_AUTHORS").replace(':', ", "),
                product: name,
                copyright: String::new(),
            },
            no_manifest: false,
        }
    }

    /// An SVG file, drawn at every size Windows shows an icon at, or an `.ico` file, taken as it is; which one it is the content
    /// says, not the name. An SVG needs the feature `svg` (off by default).
    #[must_use]
    pub fn icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// The name the Task Manager and the "Open with" menu give the application.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.version.description = text.into();
        self
    }

    #[must_use]
    pub fn product(mut self, text: impl Into<String>) -> Self {
        self.version.product = text.into();
        self
    }

    #[must_use]
    pub fn company(mut self, text: impl Into<String>) -> Self {
        self.version.company = text.into();
        self
    }

    #[must_use]
    pub fn copyright(mut self, text: impl Into<String>) -> Self {
        self.version.copyright = text.into();
        self
    }

    /// Leaves out the application manifest (`src/app.manifest`: paths over 260 characters, UTF-8 as the code page of C libraries,
    /// the scale of each monitor, the current look of system dialogs), for an application that links its own.
    #[must_use]
    pub fn without_manifest(mut self) -> Self {
        self.no_manifest = true;
        self
    }

    /// Links the resources into every binary of the package; does nothing for a target other than Windows.
    #[expect(clippy::print_stdout, reason = "how a build script talks to cargo")]
    pub fn embed(&self) -> Result<(), BuildError> {
        println!("cargo::rerun-if-changed=build.rs");
        if let Some(icon) = &self.icon {
            println!("cargo::rerun-if-changed={}", icon.display());
        }
        // The target's, not the host's `cfg!(windows)`: a build script runs where the compiler does.
        if cargo_variable("CARGO_CFG_TARGET_OS")? != "windows" {
            return Ok(());
        }
        let architecture = cargo_variable("CARGO_CFG_TARGET_ARCH")?;
        let machine = coff::Machine::of(&architecture).ok_or(BuildError::Architecture(architecture))?;
        let object = self.object(machine)?;
        let path = Path::new(&cargo_variable("OUT_DIR")?).join(OBJECT_FILE);
        std::fs::write(&path, object).map_err(|source| BuildError::Write {
            path: path.clone(),
            source,
        })?;
        println!("cargo::rustc-link-arg-bins={}", path.display());
        Ok(())
    }

    fn object(&self, machine: coff::Machine) -> Result<Vec<u8>, BuildError> {
        let mut resources = Vec::new();
        if let Some(path) = &self.icon {
            let file = std::fs::read(path).map_err(|source| BuildError::Read {
                path: path.clone(),
                source,
            })?;
            let file = if ico::is_ico(&file) { file } else { drawn(path, &file)? };
            let icon = ico::resources(&file, ICON_RESOURCE_ID).map_err(|source| BuildError::Icon {
                path: path.clone(),
                source,
            })?;
            resources.extend(icon);
        }
        resources.push(self.version.resource());
        if !self.no_manifest {
            resources.push(Resource {
                kind: ResourceType::Manifest,
                id: MANIFEST_ID,
                data: MANIFEST.to_vec(),
            });
        }
        Ok(coff::object(machine, resources))
    }
}

fn cargo_variable(name: &'static str) -> Result<String, BuildError> {
    std::env::var(name).map_err(|_| BuildError::NotABuildScript(name))
}

/// The `.ico` file of an SVG.
#[cfg(feature = "svg")]
fn drawn(path: &Path, file: &[u8]) -> Result<Vec<u8>, BuildError> {
    let pictures = svg::pictures(file).map_err(|error| BuildError::Svg {
        path: path.to_owned(),
        reason: error.to_string(),
    })?;
    ico::write(&pictures).map_err(|source| BuildError::Icon {
        path: path.to_owned(),
        source,
    })
}

#[cfg(not(feature = "svg"))]
fn drawn(path: &Path, file: &[u8]) -> Result<Vec<u8>, BuildError> {
    let path = path.to_owned();
    Err(if file.trim_ascii_start().starts_with(b"<") {
        BuildError::SvgNotBuilt { path }
    } else {
        BuildError::Icon {
            path,
            source: IcoError::NotAnIcon,
        }
    })
}
