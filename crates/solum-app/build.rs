// SPDX-License-Identifier: GPL-3.0-or-later
//! En Windows, el ícono y los datos que el Explorador muestra del programa.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=recursos/solum.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("recursos/solum.ico")
            .set("ProductName", "Solum")
            .set("FileDescription", "Solum")
            .set("LegalCopyright", "GPL-3.0-or-later")
            .set_language(0x0C0A)
            .compile()?;
    }
    Ok(())
}
