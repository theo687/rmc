//! Bettet unter Windows das Programmsymbol in die .exe ein.

fn main() {
    println!("cargo:rerun-if-changed=app-icon.rc");
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
    // Kein Manifest: das bringt GPUI selbst mit.
    #[cfg(windows)]
    embed_resource::compile("app-icon.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("Programmsymbol nicht eingebettet");
}
