//! The icon, the manifest and the version information of the Windows executable.

fn main() {
    zelazo_build::WindowsResources::from_cargo()
        .icon("assets/icon.svg")
        .embed()
        .expect("the resources of the executable");
}
