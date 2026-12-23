fn main() {
    slint_build::compile("ui/app.slint").expect("invalid interface");
    // The .exe icon (desktop and taskbar on Windows).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=packaging/windows/calma.ico");
        winresource::WindowsResource::new()
            .set_icon("packaging/windows/calma.ico")
            .compile()
            .expect("could not add the icon to the .exe");
    }
}
