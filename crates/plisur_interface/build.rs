//! Compile l'interface (`ui/plisur.slint`) en code Rust ; une erreur de l'interface arrête la compilation, avec le
//! fichier et la ligne.
//!
//! En profil `debug` (celui des tests), le code produit garde les informations de débogage dont le backend de test de
//! Slint a besoin pour retrouver les éléments par leur libellé accessible ; en `release`, non (binaire plus léger).

//!
//! Pour Windows, l'icône de Plisur (`communication/gardien/plisur_gardien.ico`) et le nom du programme sont intégrés à l'exécutable :
//! sans eux, la barre des tâches et l'explorateur montrent une icône générique de Windows (constat du 23/12).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let debug = std::env::var("PROFILE").is_ok_and(|p| p == "debug");
    println!("cargo:rerun-if-env-changed=PROFILE");
    slint_build::compile_with_config(
        "ui/plisur.slint",
        slint_build::CompilerConfiguration::new().with_debug_info(debug),
    )
    .map_err(|e| format!("{e:?}"))?;
    // Le script tourne sur la machine qui compile : c'est le système visé qui compte, pas celui de la compilation.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        let icone = "../../communication/gardien/plisur_gardien.ico";
        println!("cargo:rerun-if-changed={icone}");
        let mut r = winresource::WindowsResource::new();
        r.set_icon(icone)
            .set("ProductName", "Plisur")
            .set("FileDescription", "Plisur")
            .set("CompanyName", "Untelec (Guillaume Piron)")
            .set("LegalCopyright", "Guillaume Piron (Untelec), AGPL-3.0-or-later")
            .set("OriginalFilename", "plisur-interface.exe");
        r.compile()?;
    }
    Ok(())
}
