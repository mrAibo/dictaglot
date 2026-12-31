fn main() {
    println!("cargo:rerun-if-changed=assets/dictaglot.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/dictaglot.ico")
            .set("ProductName", "Dictaglot")
            .set("FileDescription", "Dictaglot")
            .compile()
            .expect("Windows resource compiler");
    }
}
