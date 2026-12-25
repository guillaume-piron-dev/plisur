//! Pour Windows, le nom, la version, l'éditeur et l'icône de Plisur dans `plisur.exe`, `plisur-agent.exe` et
//! `plisur-mcp.exe` : sans eux, rien dans leurs propriétés ne dit d'où ils viennent. Seulement dans ces trois programmes,
//! jamais dans la bibliothèque : `plisur-interface.exe` porte déjà la sienne.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    // Le script tourne sur la machine qui compile : c'est le système visé qui compte.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        let icone = "../../communication/gardien/plisur_gardien.ico";
        println!("cargo:rerun-if-changed={icone}");
        for (programme, role) in [
            ("plisur", "Plisur, ligne de commande"),
            ("plisur-agent", "Plisur, réception automatique"),
            ("plisur-mcp", "Plisur, serveur MCP pour un agent IA"),
        ] {
            // Un dossier par programme : chaque ressource compilée porte le même nom de fichier.
            let sortie = std::path::Path::new(&std::env::var("OUT_DIR")?).join(programme);
            std::fs::create_dir_all(&sortie)?;
            let mut r = winresource::WindowsResource::new();
            r.set_output_directory(&sortie.to_string_lossy())
                .set_icon(icone)
                .set("ProductName", "Plisur")
                .set("FileDescription", role)
                .set("CompanyName", "Untelec (Guillaume Piron)")
                .set("LegalCopyright", "Guillaume Piron (Untelec), AGPL-3.0-or-later")
                .set("OriginalFilename", &format!("{programme}.exe"));
            r.compile_for(programme)?;
        }
    }
    Ok(())
}
