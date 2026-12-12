//! Message ids of the Polish (fallback) translations as Rust constants: a misspelled id does not compile.

fn main() {
    println!("cargo::rerun-if-changed=locales/pl.ftl");
    let source = std::fs::read_to_string("locales/pl.ftl").expect("locales/pl.ftl is part of the example");
    let code = zelazo_i18n::rust_constants(&source).expect("the Polish translations parse");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("ids.rs"), code).expect("OUT_DIR is writable");
}
