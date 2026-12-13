use std::{env, fs, path::PathBuf};
fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let asset = match env::var("CARGO_PKG_NAME").unwrap().as_str() {
        "ntfs-desktop" => "gui/Assets/NtfsTracer.ico",
        "mail-desktop" => "assets/MailViewer.ico",
        _ => unreachable!(),
    };
    let icon = manifest.join("../../..").join(asset);
    println!("cargo:rerun-if-changed={}", icon.display());
    let rc = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.rc");
    fs::write(
        &rc,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .expect("Windows icon");
}
