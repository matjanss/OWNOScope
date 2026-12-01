//! Puts the icon into the Windows program file.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/images/logo-icon.ico");
    // The resource compiler comes with Microsoft's tools, which only Windows has.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/images/logo-icon.ico");
        resource.set("ProductName", "OWNO Scope");
        resource.set("FileDescription", "OWNO Scope");
        resource.compile().expect("the icon could not be added to the program");
    }
}
