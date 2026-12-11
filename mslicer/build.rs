#[cfg(target_os = "windows")]
fn main() {
    let mut res = winres::WindowsResource::new();
    res.set_icon("../dist/icon/icon.ico");
    res.set_manifest(include_str!("../dist/windows/manifest.xml"));
    res.compile().unwrap();
}

#[cfg(not(target_os = "windows"))]
fn main() {}
