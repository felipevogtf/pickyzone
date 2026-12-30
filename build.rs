//! Embeds the icon in the program, and the name that Windows shows in the Task Manager and in the startup apps.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "PickyZone")
        .set("FileDescription", "PickyZone")
        .set("CompanyName", "Felipe Vogt")
        .set("LegalCopyright", "© 2026 Felipe Vogt. MIT license")
        .compile()
}
