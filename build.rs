fn main() {
    println!("cargo:rerun-if-changed=assets/knox-launcher.ico");
    println!("cargo:rerun-if-changed=assets/knox-launcher.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(error) = embed_resource::compile("assets/knox-launcher.rc", embed_resource::NONE)
            .manifest_optional()
    {
        panic!("failed to embed the Windows icon: {error}");
    }
}
