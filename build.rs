fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_APP").is_some() {
        embed_windows_icon();
    }
}

#[cfg(windows)]
fn embed_windows_icon() {
    println!("cargo:rerun-if-changed=assets/icons/inki-icon.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icons/inki-icon.ico");
    res.compile()
        .expect("failed to compile Windows icon resource");
}
