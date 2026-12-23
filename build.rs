fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        r.set_manifest_file("assets/app.manifest");
        r.set("ProductName", "GameOverlay");
        r.set("FileDescription", "GameOverlay: performance overlay for games");
        r.compile().expect("couldn't embed the icon");
    }
}
