fn main() {
    println!("cargo:rerun-if-changed=assets/glance.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/glance.ico")
            .set("ProductName", "Glance")
            .set("FileDescription", "Glance – instant preview for File Explorer");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
}
