fn main() {
    // The Fluent style is used on every platform so the interface looks and behaves
    // the same everywhere (and screenshots in the documentation match).
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint UI compiles");
}
