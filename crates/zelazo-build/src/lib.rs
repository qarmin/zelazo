//! For the build script of an application: the icon and the version information inside its Windows executable.
//!
//! The resources are written as a COFF object that every linker takes, so neither `rc.exe` nor `windres` is needed and a
//! build from Linux works the same. A window without `WindowOptions::icon` shows the icon found here.
//!
//! ```no_run
//! // build.rs
//! zelazo_build::WindowsResources::from_cargo()
//!     .icon("assets/icon.ico")
//!     .embed()
//!     .expect("the resources of the executable");
//! ```

mod coff;
mod ico;
mod version;

use std::path::{Path, PathBuf};

pub use ico::{IcoError, IconPicture, write_ico};
use version::VersionInfo;

/// The ordinal of the icon group. `zelazo-shell` looks for the same number (`exe_icon.rs`).
pub const ICON_RESOURCE_ID: u16 = 1;

const OBJECT_FILE: &str = "zelazo_resources.o";

#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    #[error("{} cannot be read: {source}", path.display())]
    Read { path: PathBuf, source: std::io::Error },
    #[error("{} cannot be written: {source}", path.display())]
    Write { path: PathBuf, source: std::io::Error },
    #[error("{}: {source}", path.display())]
    Icon { path: PathBuf, source: IcoError },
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
        }
    }

    /// An `.ico` file with every size it is shown at (`just icon FILE.svg FILE.ico` makes one).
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
            let icon = ico::resources(&file, ICON_RESOURCE_ID).map_err(|source| BuildError::Icon {
                path: path.clone(),
                source,
            })?;
            resources.extend(icon);
        }
        resources.push(self.version.resource());
        Ok(coff::object(machine, resources))
    }
}

fn cargo_variable(name: &'static str) -> Result<String, BuildError> {
    std::env::var(name).map_err(|_| BuildError::NotABuildScript(name))
}
