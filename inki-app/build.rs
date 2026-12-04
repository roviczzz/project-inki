fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_APP").is_some() {
        embed_windows_icon();
    }
}

#[cfg(windows)]
fn embed_windows_icon() {
    use std::path::PathBuf;

    use image::imageops::FilterType;
    use image::ImageFormat;

    println!("cargo:rerun-if-changed=assets/icons/favicon.png");

    let img =
        image::open("assets/icons/favicon.png").expect("failed to open assets/icons/favicon.png");
    let resized = img.resize_exact(256, 256, FilterType::Lanczos3);

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR not set"));
    let ico_path = out_dir.join("inki.ico");
    resized
        .save_with_format(&ico_path, ImageFormat::Ico)
        .expect("failed to encode inki.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().expect("OUT_DIR path is not valid UTF-8"));
    res.compile()
        .expect("failed to compile Windows icon resource");
}
