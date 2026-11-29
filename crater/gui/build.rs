// embute o ícone no .exe do Windows (a barra de tarefas e o atalho usam o primeiro ícone do executável)
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/regolith.rc", embed_resource::NONE)
            .manifest_optional()
            .ok();
    }
    println!("cargo:rerun-if-changed=assets/regolith.ico");
    println!("cargo:rerun-if-changed=assets/regolith.rc");
}
