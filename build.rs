//! Met le logo (icone/logo.ico) dans l'exe : c'est l'icône de l'explorateur et des raccourcis.
fn main() {
    println!("cargo:rerun-if-changed=icone/logo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut ressources = winresource::WindowsResource::new();
        ressources.set_icon("icone/logo.ico");
        ressources.set("FileDescription", "Tableau de bord Asterobot");
        ressources.set("ProductName", "Tableau de bord Asterobot");
        ressources
            .compile()
            .expect("impossible de mettre l'icône dans l'exe");
    }
}
