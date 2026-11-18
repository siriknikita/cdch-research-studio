fn main() {
    // The Fluent style is used on every platform so the interface looks and behaves
    // the same everywhere (and screenshots in the documentation match).
    // Element debug information is needed by the interface tests (Slint's
    // ElementHandle API); release binaries are built without it.
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(!release);
    println!("cargo:rerun-if-env-changed=PROFILE");
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint UI compiles");
}
