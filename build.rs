fn main() {
    println!("cargo:rerun-if-changed=assets/voice-auto.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/voice-auto.ico")
            .set("ProductName", "Voice Auto")
            .set("FileDescription", "Voice Auto")
            .compile()
            .expect("Windows resource compiler");
    }
}
