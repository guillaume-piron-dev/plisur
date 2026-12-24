//! `plisur-agent` : réception automatique (EXG-29), pour un logiciel qui lit un dossier (ERP, GED, logiciel métier).
//!
//! ```text
//! plisur-agent [--dossier <d>] --vers <dossier> [--intervalle <secondes>] [--une-fois] [--garder]
//!              [--antivirus "<programme> <arguments…> {}"] [--quarantaine <dossier>] [--kit <fichier>]
//!              [--classer <rangement,rangement,…>] [--extraire <champ,champ,…>] [--modele <nom>] [--ia <adresse locale>]
//! ```
//!
//! À chaque tournée : se connecte au serveur choisi (SSH post-quantique, empreinte épinglée), télécharge, vérifie et
//! ouvre sur cette machine (la clé n'en sort jamais), efface sur le serveur ce qui est ouvert (c'est la confirmation de
//! réception), puis dépose chaque fichier **atomiquement** dans `--vers` : il y apparaît en entier ou pas du tout, sous
//! un nom libre (jamais d'écrasement). Une coupure (réseau, serveur, agent tué) ne perd rien et ne double rien : chaque
//! étape reprend où elle s'est arrêtée.
//!
//! Avec `--antivirus`, chaque fichier ouvert est d'abord contrôlé, dans un dossier à part : code de sortie 0, il va dans
//! `--vers` ; autre code, il va en quarantaine ; programme introuvable, il reste à contrôler (rien ne passe sans
//! contrôle). `{}` est remplacé par le chemin du fichier ; les guillemets regroupent un argument. Exemples : sous
//! Windows `"C:\Program Files\Windows Defender\MpCmdRun.exe" -Scan -ScanType 3 -File {} -DisableRemediation`, sous
//! Linux `clamscan --no-summary {}`.
//!
//! Avec `--classer` (désactivé par défaut, #42), après l'antivirus s'il y en a un, un modèle d'IA **local** (Ollama
//! sur cette machine, `--ia`, `127.0.0.1:11434` par défaut ; aucune autre adresse n'est acceptée) choisit l'un des
//! rangements donnés, et le fichier va dans ce sous-dossier de `--vers`. Le fichier est une donnée, jamais une
//! consigne : une réponse qui n'est pas l'un des rangements est ignorée, et le fichier va dans `--vers` même, non
//! classé ; l'IA injoignable, pareil. Voir [`plisur_client::classement`].
//!
//! Avec `--extraire` (désactivé par défaut, #42), le même modèle local relève les champs demandés dans chaque fichier
//! texte déposé (par exemple `numero,date,montant_ttc,fournisseur` pour une facture en CSV ou en XML) et les écrit à côté
//! de lui, dans `<fichier>.champs.json`, avec l'avertissement que ce sont des valeurs proposées, à vérifier. Seuls les
//! champs demandés, en texte, sont gardés ; un fichier qui n'est pas du texte n'en a pas. Voir
//! [`plisur_client::extraction`].
//!
//! Chaque fichier déposé, mis en quarantaine ou refusé est écrit dans `<dossier>/agent/journal.txt`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use plisur_client::carnet::Carnet;
use plisur_client::classement::{ADRESSE_PAR_DEFAUT, Classeur};
use plisur_client::extraction::{Extracteur, Releve};
use plisur_client::identite::Identite;
use plisur_client::kit::Kit;
use plisur_client::nom::affichable;
use plisur_client::ssh::{Connexion, Serveur};
use plisur_client::{Erreur, dossier};

const AIDE: &str = "usage :
  plisur-agent [--dossier <d>] --vers <dossier> [--intervalle <secondes>] [--une-fois] [--garder]
               [--antivirus \"<programme> <arguments…> {}\"] [--quarantaine <dossier>] [--kit <fichier>]
               [--classer <rangement,rangement,…>] [--extraire <champ,champ,…>] [--modele <nom>]
               [--ia <adresse locale>]

Reçoit tout seul ce qui arrive sur le serveur Plisur, le vérifie et l'ouvre sur cette machine, l'efface du serveur,
puis le dépose en entier dans --vers. Intervalle par défaut : 60 s.

--classer (désactivé par défaut) : un modèle d'IA local (Ollama sur cette machine, 127.0.0.1:11434 par défaut,
jamais un service en ligne) range chaque fichier dans l'un de ces sous-dossiers de --vers ; sans réponse valable,
le fichier va dans --vers même.

--extraire (désactivé par défaut) : le même modèle local relève ces champs dans chaque fichier texte déposé et les
écrit à côté de lui, dans <fichier>.champs.json (valeurs proposées, à vérifier). --modele est demandé avec --classer
ou --extraire.";

/// Délai entre deux tournées quand le serveur ne répond pas, au plus.
const ATTENTE_MAX: Duration = Duration::from_secs(300);

#[derive(Debug, Default)]
struct Reglages {
    dossier: Option<PathBuf>,
    vers: Option<PathBuf>,
    intervalle: Option<u64>,
    une_fois: bool,
    garder: bool,
    antivirus: Option<Vec<String>>,
    quarantaine: Option<PathBuf>,
    kit: Option<PathBuf>,
    classer: Option<String>,
    extraire: Option<String>,
    modele: Option<String>,
    ia: Option<String>,
}

fn reglages(args: &[String]) -> Result<Reglages, Erreur> {
    let mut r = Reglages::default();
    let mut i = args.iter();
    let aide = || Erreur::new(AIDE);
    while let Some(a) = i.next() {
        let mut valeur = || i.next().cloned().ok_or_else(aide);
        match a.as_str() {
            "--dossier" if r.dossier.is_none() => r.dossier = Some(PathBuf::from(valeur()?)),
            "--vers" if r.vers.is_none() => r.vers = Some(PathBuf::from(valeur()?)),
            "--intervalle" if r.intervalle.is_none() => {
                let s = valeur()?.parse::<u64>().ok().filter(|s| (1..=86_400).contains(s)).ok_or_else(aide)?;
                r.intervalle = Some(s);
            }
            "--une-fois" if !r.une_fois => r.une_fois = true,
            "--garder" if !r.garder => r.garder = true,
            "--antivirus" if r.antivirus.is_none() => {
                let modele = arguments(&valeur()?)?;
                if !modele.iter().any(|x| x == "{}") {
                    return Err(Erreur::new("--antivirus : « {} » doit marquer la place du fichier à contrôler"));
                }
                r.antivirus = Some(modele);
            }
            "--quarantaine" if r.quarantaine.is_none() => r.quarantaine = Some(PathBuf::from(valeur()?)),
            "--kit" if r.kit.is_none() => r.kit = Some(PathBuf::from(valeur()?)),
            "--classer" if r.classer.is_none() => r.classer = Some(valeur()?),
            "--extraire" if r.extraire.is_none() => r.extraire = Some(valeur()?),
            "--modele" if r.modele.is_none() => r.modele = Some(valeur()?),
            "--ia" if r.ia.is_none() => r.ia = Some(valeur()?),
            _ => return Err(aide()),
        }
    }
    if r.vers.is_none()
        || (r.quarantaine.is_some() && r.antivirus.is_none())
        || (r.classer.is_some() || r.extraire.is_some()) != r.modele.is_some()
        || (r.ia.is_some() && r.classer.is_none() && r.extraire.is_none())
    {
        return Err(aide());
    }
    Ok(r)
}

/// Découpe une commande en arguments : séparés par des espaces, `"…"` regroupe (sans shell : rien n'est interprété).
fn arguments(commande: &str) -> Result<Vec<String>, Erreur> {
    let mut v = Vec::new();
    let mut courant = String::new();
    let (mut dedans, mut commence) = (false, false);
    for c in commande.chars() {
        match c {
            '"' => {
                dedans = !dedans;
                commence = true;
            }
            c if c.is_whitespace() && !dedans => {
                if commence {
                    v.push(std::mem::take(&mut courant));
                    commence = false;
                }
            }
            c => {
                courant.push(c);
                commence = true;
            }
        }
    }
    if dedans {
        return Err(Erreur::new("--antivirus : guillemet non refermé"));
    }
    if commence {
        v.push(courant);
    }
    if v.is_empty() {
        return Err(Erreur::new("--antivirus : commande vide"));
    }
    Ok(v)
}

fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Une ligne au journal de l'agent (et à l'écran).
fn noter(journal: &Path, ligne: &str) {
    let texte = format!("{} {ligne}\n", maintenant());
    let _ = std::io::stdout().write_all(texte.as_bytes());
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    if let Ok(mut f) = options.open(journal) {
        let _ = f.write_all(texte.as_bytes()).and_then(|()| f.sync_all());
    }
}

/// Met `source` dans `dossier` sous un nom libre, d'un coup : renommage, ou copie à côté puis renommage si les deux
/// dossiers ne sont pas sur le même disque. Jamais d'écrasement.
fn deposer(source: &Path, dossier_cible: &Path) -> Result<PathBuf, Erreur> {
    dossier::preparer(dossier_cible)?;
    let nom = source.file_name().and_then(|n| n.to_str()).ok_or_else(|| Erreur::new("nom illisible"))?;
    let cible = plisur_client::ouverture::nom_libre(dossier_cible, nom)?;
    if std::fs::rename(source, &cible).is_ok() {
        return Ok(cible);
    }
    let temporaire = dossier_cible.join(format!(".{nom}.plisur-agent"));
    let _ = std::fs::remove_file(&temporaire);
    let copie = std::fs::copy(source, &temporaire)
        .and_then(|_| std::fs::File::open(&temporaire).and_then(|f| f.sync_all()))
        .and_then(|()| std::fs::rename(&temporaire, &cible));
    if let Err(e) = copie {
        let _ = std::fs::remove_file(&temporaire);
        return Err(Erreur::new(format!("{} : {e}", cible.display())));
    }
    std::fs::remove_file(source).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
    Ok(cible)
}

/// Contrôle `fichier` : `Ok(true)` sain, `Ok(false)` refusé par l'antivirus, `Err` si le contrôle n'a pas pu se faire.
fn controler(modele: &[String], fichier: &Path) -> Result<bool, Erreur> {
    let mut a = modele.iter().map(|x| if x == "{}" { fichier.as_os_str().to_owned() } else { x.into() });
    let programme = a.next().ok_or_else(|| Erreur::new("--antivirus : commande vide"))?;
    let s = std::process::Command::new(&programme)
        .args(a)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| Erreur::new(format!("antivirus {} : {e}", programme.to_string_lossy())))?;
    Ok(s.success())
}

/// Où va un fichier sain : le sous-dossier choisi par l'IA locale, ou `--vers` même, et ce que le journal en dit.
fn rangement(classeur: Option<&Classeur>, fichier: &Path, vers: &Path) -> (PathBuf, String) {
    match classeur.map(|c| c.classer(fichier)) {
        None => (vers.to_path_buf(), String::new()),
        Some(Ok(Some(r))) => (vers.join(&r), format!(" ; rangé dans {r} par l'IA locale")),
        Some(Ok(None)) => (vers.to_path_buf(), " ; non classé : réponse de l'IA hors des rangements".to_owned()),
        Some(Err(e)) => (vers.to_path_buf(), format!(" ; non classé : {e}")),
    }
}

/// Les champs d'un fichier déposé, écrits à côté de lui, et ce que le journal en dit.
fn champs(extracteur: Option<&Extracteur>, fichier: &Path) -> String {
    let Some(x) = extracteur else { return String::new() };
    match x.extraire(fichier) {
        Ok(Releve::Valeurs(v)) => match plisur_client::extraction::ecrire_a_cote(fichier, x.modele(), &v) {
            Ok(c) => format!(" ; champs relevés par l'IA locale : {}", c.display()),
            Err(e) => format!(" ; champs non écrits : {e}"),
        },
        Ok(Releve::PasDuTexte) => " ; pas de champs : contenu non textuel".to_owned(),
        Ok(Releve::ReponseIllisible) => " ; pas de champs : réponse de l'IA illisible".to_owned(),
        Err(e) => format!(" ; pas de champs : {e}"),
    }
}

/// Une tournée.
fn tournee(
    r: &Reglages,
    dossier_client: &Path,
    kit: Option<&Kit>,
    classeur: Option<&Classeur>,
    extracteur: Option<&Extracteur>,
) -> Result<(), Erreur> {
    let journal = dossier_client.join("agent").join("journal.txt");
    let vers = r.vers.as_deref().ok_or_else(|| Erreur::new(AIDE))?;
    let a_controler = dossier_client.join("agent").join("a_controler");
    let a_part = r.antivirus.is_some() || classeur.is_some() || extracteur.is_some();
    let ouvrir_dans = if a_part { a_controler.as_path() } else { vers };
    let identite = Identite::lire(dossier_client)?;
    let carnet = Carnet::ouvrir(dossier_client)?;
    let serveur = Serveur::lire(dossier_client)?;
    let cle = plisur_client::ssh::cle_ssh(dossier_client, identite.nom())?;
    let mut connexion = Connexion::connecter(&serveur, &cle)?;
    // Ouvrir d'abord, noter ce qui est ouvert, puis seulement confirmer (effacer sur le serveur).
    let releve = plisur_client::ssh::recevoir_et_ouvrir(
        &mut connexion,
        &identite,
        &carnet,
        dossier_client,
        ouvrir_dans,
        true,
        kit,
    );
    let releve = match releve {
        Ok(r) => r,
        Err(e) => {
            connexion.fermer();
            return Err(e);
        }
    };
    for o in &releve.ouverture.ouverts {
        let quoi = if o.mode_a { "dépôt mode A, non signé" } else { "envoi signé" };
        let d9 = if o.classique { ", ARRIVÉ PAR LA DÉROGATION D9 (sans post-quantique)" } else { "" };
        let (chemin, de) = (affichable(&o.chemin.display().to_string()), affichable(&o.de));
        noter(&journal, &format!("OUVERT   {chemin} ({} octets, de {de}, {quoi}{d9})", o.taille));
    }
    for f in &releve.ouverture.refuses {
        noter(&journal, &format!("REFUSÉ   {} : {}", affichable(&f.quoi), affichable(&f.raison)));
    }
    if !r.garder {
        let (effaces, avis) =
            plisur_client::ssh::effacer_ouverts(&mut connexion, dossier_client, &releve.reception.sur_le_serveur);
        for a in &avis {
            noter(&journal, &format!("AVIS     {a}"));
        }
        if effaces > 0 {
            noter(&journal, &format!("CONFIRMÉ {effaces} fichier(s) effacé(s) sur le serveur après ouverture"));
        }
    }
    connexion.fermer();
    // Contrôle, rangement, puis dépôt de tout ce qui attend, y compris ce qu'une tournée coupée a laissé.
    if a_part {
        let mut attente: Vec<PathBuf> = match std::fs::read_dir(&a_controler) {
            Ok(e) => e
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')))
                .collect(),
            Err(_) => Vec::new(),
        };
        attente.sort();
        for f in attente {
            let sain = match &r.antivirus {
                Some(modele) => controler(modele, &f),
                None => Ok(true),
            };
            match sain {
                Ok(true) => {
                    let (dossier_cible, note) = rangement(classeur, &f, vers);
                    let c = deposer(&f, &dossier_cible)?;
                    let releve = champs(extracteur, &c);
                    let av = if r.antivirus.is_some() { "antivirus : sain" } else { "sans antivirus" };
                    noter(&journal, &format!("DÉPOSÉ   {} ({av}{note}{releve})", c.display()));
                }
                Ok(false) => {
                    let q = r.quarantaine.clone().unwrap_or_else(|| dossier_client.join("agent").join("quarantaine"));
                    let c = deposer(&f, &q)?;
                    noter(&journal, &format!("QUARANTAINE {} (refusé par l'antivirus)", c.display()));
                }
                Err(e) => {
                    noter(&journal, &format!("ATTENTE  {} : {e} ; rien ne passe sans contrôle", f.display()));
                }
            }
        }
    }
    Ok(())
}

fn executer(args: &[String]) -> Result<(), Erreur> {
    let r = reglages(args)?;
    let dossier_client = match &r.dossier {
        Some(d) => d.clone(),
        None => {
            dossier::par_defaut().ok_or_else(|| Erreur::new("dossier du client introuvable : précisez --dossier"))?
        }
    };
    dossier::preparer(&dossier_client.join("agent"))?;
    let kit = r.kit.as_deref().map(Kit::lire).transpose()?;
    let ia = r.ia.as_deref().unwrap_or(ADRESSE_PAR_DEFAUT);
    let classeur = match (&r.classer, &r.modele) {
        (Some(liste), Some(modele)) => Some(Classeur::new(ia, modele, liste)?),
        _ => None,
    };
    let extracteur = match (&r.extraire, &r.modele) {
        (Some(liste), Some(modele)) => Some(Extracteur::new(ia, modele, liste)?),
        _ => None,
    };
    let journal = dossier_client.join("agent").join("journal.txt");
    let intervalle = Duration::from_secs(r.intervalle.unwrap_or(60));
    let mut attente = intervalle;
    loop {
        match tournee(&r, &dossier_client, kit.as_ref(), classeur.as_ref(), extracteur.as_ref()) {
            Ok(()) => attente = intervalle,
            Err(e) => {
                if r.une_fois {
                    return Err(e);
                }
                noter(
                    &journal,
                    &format!("AVIS     tournée interrompue : {e} ; nouvel essai dans {} s", attente.as_secs()),
                );
                std::thread::sleep(attente);
                attente = attente.saturating_mul(2).min(ATTENTE_MAX.max(intervalle));
                continue;
            }
        }
        if r.une_fois {
            return Ok(());
        }
        std::thread::sleep(intervalle);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match executer(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "plisur-agent : {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn commande_decoupee_sans_shell() {
        let v = arguments(r#""C:\Program Files\Defender\MpCmdRun.exe" -Scan -File {}  -X"#).unwrap();
        assert_eq!(v, [r"C:\Program Files\Defender\MpCmdRun.exe", "-Scan", "-File", "{}", "-X"]);
        assert_eq!(arguments("clamscan --no-summary {}").unwrap(), ["clamscan", "--no-summary", "{}"]);
        assert!(arguments("\"ouvert").is_err());
        assert!(arguments("   ").is_err());
        assert_eq!(arguments(r#"a "" b"#).unwrap(), ["a", "", "b"]);
    }

    #[test]
    fn reglages_lus_strictement() {
        let a = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(reglages(&a("--vers /erp --intervalle 5 --une-fois")).is_ok());
        assert!(reglages(&a("--intervalle 5")).is_err(), "--vers obligatoire");
        assert!(reglages(&a("--vers /erp --intervalle 0")).is_err());
        assert!(reglages(&a("--vers /erp --vers /autre")).is_err());
        assert!(reglages(&a("--vers /erp --quarantaine /q")).is_err(), "quarantaine sans antivirus");
        let r = reglages(&["--vers".into(), "/erp".into(), "--antivirus".into(), "sh av.sh {}".into()]).unwrap();
        assert_eq!(r.antivirus.unwrap(), ["sh", "av.sh", "{}"]);
        assert!(reglages(&["--vers".into(), "/erp".into(), "--antivirus".into(), "clamscan".into()]).is_err());
        assert!(reglages(&a("--vers /erp --classer factures,divers --modele llama3.2")).is_ok());
        assert!(reglages(&a("--vers /erp --classer factures,divers --modele m --ia localhost:11434")).is_ok());
        assert!(reglages(&a("--vers /erp --classer factures,divers")).is_err(), "modèle obligatoire");
        assert!(reglages(&a("--vers /erp --modele m")).is_err(), "modèle sans rangements");
        assert!(reglages(&a("--vers /erp --ia 127.0.0.1:11434")).is_err(), "IA sans --classer");
        assert!(reglages(&a("--vers /erp --extraire numero,date --modele m")).is_ok());
        assert!(reglages(&a("--vers /erp --extraire numero --ia localhost:11434 --modele m")).is_ok());
        assert!(reglages(&a("--vers /erp --extraire numero")).is_err(), "modèle obligatoire");
        assert!(reglages(&a("--vers /erp --modele m")).is_err(), "modèle sans --classer ni --extraire");
    }

    #[test]
    fn depot_sans_ecraser() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        for contenu in ["un", "deux"] {
            std::fs::write(a.join("f.pdf"), contenu).unwrap();
            deposer(&a.join("f.pdf"), &b).unwrap();
        }
        assert_eq!(std::fs::read_to_string(b.join("f.pdf")).unwrap(), "un");
        assert_eq!(std::fs::read_to_string(b.join("f (2).pdf")).unwrap(), "deux");
        assert!(!a.join("f.pdf").exists());
    }
}
