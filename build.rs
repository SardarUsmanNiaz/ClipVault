fn main() {
    slint_build::compile("ui/app.slint").expect("the interface should compile");

    println!("cargo::rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("FileDescription", "ClipVault")
        .set("ProductName", "ClipVault")
        .compile()
        .expect("the icon should be added to the program");
}
