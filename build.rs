//! Se houver um icone.ico na raiz do projeto, ele vira o ícone do .exe.

fn main() {
    println!("cargo:rerun-if-changed=icone.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() || !std::path::Path::new("icone.ico").exists() {
        return;
    }
    let icon = std::fs::canonicalize("icone.ico").expect("caminho do ícone");
    let icon = icon.display().to_string().replace("\\\\?\\", "").replace('\\', "/");
    let script = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("icone.rc");
    std::fs::write(&script, format!("1 ICON \"{icon}\"\n")).expect("gravar icone.rc");
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_optional()
        .expect("compilar o ícone");
}
