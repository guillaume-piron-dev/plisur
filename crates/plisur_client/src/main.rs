//! `plisur` : le client Plisur en ligne de commande (phase 2). Windows, Linux et macOS.
//!
//! ```text
//! plisur [--dossier <d>] identite creer --nom <nom>
//! plisur [--dossier <d>] identite carte
//! plisur [--dossier <d>] identite cle-ssh
//! plisur [--dossier <d>] identite exporter <dossier>
//! plisur [--dossier <d>] serveur choisir <hôte> <port> <compte> <empreinte SHA256:…>
//! plisur [--dossier <d>] serveur importer <fichier de connexion> <empreinte SHA256:…>
//! plisur [--dossier <d>] serveur voir
//! plisur [--dossier <d>] serveur audit
//! plisur [--dossier <d>] serveur cle-accuses <fichier>
//! plisur [--dossier <d>] accuses
//! plisur [--dossier <d>] accuses ranger <jours>
//! plisur [--dossier <d>] accuses exporter <dossier>
//! plisur accuses verifier <dossier d'export>
//! plisur [--dossier <d>] contact ajouter <fichier>
//! plisur [--dossier <d>] contact lister
//! plisur [--dossier <d>] contact numero <nom>
//! plisur [--dossier <d>] contact verifier <nom> <numéro>
//! plisur [--dossier <d>] envoyer <contact> <fichier> (--vers-serveur <compte> | --vers-dossier <d>)
//! plisur [--dossier <d>] envois
//! plisur [--dossier <d>] reprendre <envoi> [--vers-serveur <compte> | --vers-dossier <d>]
//! plisur [--dossier <d>] abandonner <envoi>
//! plisur [--dossier <d>] recevoir --vers <d> [--garder] [--kit <fichier>]
//! plisur [--dossier <d>] ecarter <ce qui est refusé>
//! plisur [--dossier <d>] ouvrir --depuis <d> --vers <d> [--kit <fichier>]
//! plisur [--dossier <d>] kit verifier <fichier>
//! plisur [--dossier <d>] kit enregistrer <dossier ou fichier neuf>
//! plisur [--dossier <d>] kit effacer
//! plisur [--dossier <d>] diagnostic [--reseau]
//! plisur --version
//! ```
//!
//! `--vers-serveur` dépose par SFTP sur le serveur Plisur choisi, pour le compte du destinataire ; `--vers-dossier`
//! dépose dans un dossier (clé USB, partage, essais). `recevoir` télécharge `/recus` dans `<dossier>/recus/`, ouvre ce
//! qui est complet (envois signés, dépôts mode A d'après le manifeste du serveur), puis l'efface sur le serveur, sauf
//! avec `--garder`.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use plisur_client::Erreur;
use plisur_client::accuses::Remise;
use plisur_client::carnet::{Carnet, Etat};
use plisur_client::carte::Carte;
use plisur_client::envoi::{Bilan, DepotDossier, Envoi};
use plisur_client::identite::Identite;
use plisur_client::ouverture::Ouverture;
use plisur_client::ssh::{Connexion, DepotServeur, Serveur};

const AIDE: &str = "usage :
  plisur [--dossier <d>] identite creer --nom <nom>   crée votre identité, sur ce poste et nulle part ailleurs
  plisur [--dossier <d>] identite carte               votre carte de contact, à donner à vos correspondants
  plisur [--dossier <d>] identite cle-ssh             votre clé SSH publique, à donner à l'administrateur du serveur
  plisur [--dossier <d>] identite exporter <dossier>  écrit les deux fichiers de clés publiques à lui remettre
  plisur [--dossier <d>] serveur choisir <hôte> <port> <compte> <empreinte SHA256:…>
                                                      votre serveur Plisur et l'empreinte de sa clé d'hôte, donnée
                                                      par l'administrateur (jamais acceptée « à la première vue »)
  plisur [--dossier <d>] serveur importer <fichier> <empreinte SHA256:…>
                                                      la même chose, et la clé des accusés, depuis le fichier de
                                                      connexion remis par l'administrateur ; l'empreinte, elle,
                                                      vous est donnée de vive voix
  plisur [--dossier <d>] serveur voir                 le serveur choisi
  plisur [--dossier <d>] serveur audit                ce que le serveur annonce à tous (version, algorithmes),
                                                      comparé à ce que Plisur règle (sonde externe)
  plisur [--dossier <d>] serveur cle-accuses <fichier>
                                                      la clé publique du facteur (donnée par l'administrateur),
                                                      pour vérifier les accusés de réception
  plisur [--dossier <d>] accuses                      les accusés signés de vos envois : remis, à qui, quand
  plisur [--dossier <d>] accuses ranger <jours>       retire du poste les accusés des envois remis depuis plus de
                                                      <jours> jours (ce sont vos preuves : rien n'est retiré sinon)
  plisur [--dossier <d>] accuses exporter <dossier>   copie vos accusés vérifiés, la clé du facteur et un relevé
                                                      (releve.csv) dans un nouveau dossier, à donner à un tiers
  plisur accuses verifier <dossier d'export>          vérifie un export d'accusés (sans identité ni serveur)
  plisur [--dossier <d>] contact ajouter <fichier>    ajoute la carte d'un correspondant
  plisur [--dossier <d>] contact lister               vos contacts et leur état
  plisur [--dossier <d>] contact numero <nom>         le numéro de sécurité à comparer avec lui, de vive voix
  plisur [--dossier <d>] contact verifier <nom> <numéro>
                                                      le marque vérifié si le numéro est le bon
  plisur [--dossier <d>] envoyer <contact> <fichier> --vers-serveur <compte>
                                                      chiffre et signe pour un contact vérifié, par morceaux, et
                                                      dépose sur le serveur pour son compte (--vers-dossier <d> :
                                                      dans un dossier à la place)
  plisur [--dossier <d>] envois                       les envois pas encore terminés
  plisur [--dossier <d>] reprendre <envoi> [--vers-serveur <compte>]
                                                      reprend un envoi coupé, sans renvoyer ce qui est parti, vers le
                                                      compte du début (ou --vers-dossier <d>)
  plisur [--dossier <d>] abandonner <envoi>           oublie un envoi coupé qui ne se reprendra pas
  plisur [--dossier <d>] recevoir --vers <d> [--garder] [--kit <fichier>]
                                                      télécharge ce qui vous attend sur le serveur, l'ouvre, puis
                                                      l'efface sur le serveur (--garder : l'y laisse ; --kit :
                                                      rouvre aussi avec un kit de récupération, poste neuf)
  plisur [--dossier <d>] ecarter <ce qui est refusé>  met de côté un envoi refusé, ou en attente d'une suite qui ne
                                                      viendra pas, à la dernière réception : ses
                                                      fichiers, toujours chiffrés, vont dans recus/ecartes/ et
                                                      ne reviennent plus (rien n'est détruit)
  plisur [--dossier <d>] kit verifier <fichier>       vérifie qu'un kit de récupération est bien le vôtre
  plisur [--dossier <d>] kit enregistrer <dossier>    en écrit une copie lisible, à imprimer ou à ranger à part
  plisur [--dossier <d>] kit effacer                  retire le kit de ce poste, une fois une copie vérifiée
  plisur [--dossier <d>] ouvrir --depuis <d> --vers <d> [--kit <fichier>]
                                                      vérifie et ouvre ce que vous avez reçu (--kit : ce qui l'a été
                                                      sur un poste perdu)
  plisur [--dossier <d>] diagnostic [--reseau]        l'état du client sur ce poste, sans rien de secret, à lire
                                                      ou à donner au support (--reseau : essaie le serveur)
  plisur --version                                    la version de Plisur

Dossier : --dossier, sinon PLISUR_DOSSIER, sinon le dossier de données de votre compte.";

fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn executer(args: &[String]) -> Result<(), Erreur> {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dossier = match args.iter().position(|a| *a == "--dossier") {
        Some(i) => {
            let d = args.get(i.saturating_add(1)).map(|d| PathBuf::from(*d)).ok_or_else(|| Erreur::new(AIDE))?;
            args.drain(i..i.saturating_add(2));
            d
        }
        None => plisur_client::dossier::par_defaut()
            .ok_or_else(|| Erreur::new("dossier du client introuvable : précisez --dossier"))?,
    };
    let mut sortie = std::io::stdout().lock();
    let mut ecrire = |texte: &str| sortie.write_all(texte.as_bytes()).map_err(|e| Erreur::new(e.to_string()));
    match args.as_slice() {
        ["--version"] => ecrire(&format!("plisur {}\n", env!("CARGO_PKG_VERSION"))),
        ["identite", "creer", "--nom", nom] => {
            let i = Identite::creer(&dossier, nom)?;
            let carte = i.carte()?;
            ecrire(&format!(
                "Identité créée pour « {} » dans {}\nEmpreinte : {}\nVotre carte : plisur identite carte\n\nKIT DE \
                 RÉCUPÉRATION : {}\nC'est le seul moyen de rouvrir vos fichiers si ce poste est perdu. Mettez-en une \
                 copie sur une clé USB (plisur kit enregistrer <dossier>), imprimez-la ou recopiez-la, vérifiez-la \
                 (plisur kit verifier <fichier>), rangez-la loin de ce poste, puis retirez le kit d'ici : plisur kit effacer\n",
                i.nom(),
                dossier.display(),
                carte.chiffres(),
                dossier.join(plisur_client::kit::FICHIER).display()
            ))
        }
        ["kit", "verifier", fichier] => {
            let (kit, copie) =
                plisur_client::kit::verifier_copie(&dossier, std::path::Path::new(fichier), maintenant())?;
            ecrire(&format!(
                "Kit valide : il appartient à « {} » et rouvrirait vos fichiers sur un poste neuf (option --kit).\n{}",
                kit.nom(),
                if copie {
                    ""
                } else {
                    "C'est le fichier d'origine : vérifiez aussi la copie que vous gardez à part.\n"
                }
            ))
        }
        ["kit", "enregistrer", vers] => {
            let c = plisur_client::kit::enregistrer_copie(&dossier, std::path::Path::new(vers))?;
            ecrire(&format!(
                "Copie du kit : {}\nElle est EN CLAIR : qui la lit peut ouvrir vos fichiers. Imprimez-la ou rangez-la \
                 loin de ce poste, et vérifiez-la : plisur kit verifier <fichier>\n",
                c.display()
            ))
        }
        ["kit", "effacer"] => {
            plisur_client::kit::effacer(&dossier)?;
            ecrire("Kit effacé de ce poste. Gardez votre copie vérifiée : il ne se refait pas.\n")
        }
        ["identite", "carte"] => ecrire(&Identite::lire(&dossier)?.carte()?.texte()),
        ["diagnostic", options @ ..] if options.iter().all(|o| *o == "--reseau") => {
            let lignes = plisur_client::diagnostic::diagnostiquer(&dossier, !options.is_empty());
            let (t, echec) = plisur_client::diagnostic::texte(&lignes);
            ecrire(&t)?;
            plisur_client::diagnostic::erreur_si_echec(echec)
        }
        ["identite", "cle-ssh"] => {
            let i = Identite::lire(&dossier)?;
            let cle = plisur_client::ssh::cle_ssh(&dossier, i.nom())?;
            ecrire(&format!("{}\n", plisur_client::ssh::cle_ssh_publique(&cle)?))
        }
        ["identite", "exporter", vers] => {
            let c = plisur_client::cles_publiques::enregistrer(&dossier, std::path::Path::new(vers))?;
            ecrire(&format!(
                "À remettre à l'administrateur (clés publiques seulement) :\n{}\n{}\n",
                c.reception.display(),
                c.ssh.display()
            ))
        }
        ["serveur", "choisir", hote, port, compte, empreinte] => {
            let port = port.parse().map_err(|_| Erreur::new("port illisible"))?;
            let s = Serveur::nouveau(hote, port, compte, empreinte)?;
            s.enregistrer(&dossier)?;
            ecrire(&format!(
                "Serveur choisi : {}:{} , compte « {} », clé d'hôte {}.\nToute autre clé d'hôte arrêtera la \
                 connexion.\n",
                s.hote, s.port, s.compte, s.empreinte
            ))
        }
        ["serveur", "importer", fichier, empreinte] => {
            let c = plisur_client::connexion::FichierConnexion::lire(std::path::Path::new(fichier))?;
            c.enregistrer(&dossier, empreinte)?;
            ecrire(&format!(
                "Serveur choisi : {}:{} , compte « {} », empreinte conforme.{}\n",
                c.serveur.hote,
                c.serveur.port,
                c.serveur.compte,
                if c.cle_accuses.is_some() { " Clé des accusés ajoutée." } else { "" }
            ))
        }
        ["serveur", "cle-accuses", fichier] => {
            let texte = plisur_client::dossier::lire(std::path::Path::new(fichier))?;
            let (cle, deja) = plisur_client::accuses::ajouter_cle(&dossier, &texte)?;
            ecrire(&format!("{}\n", cle.message(deja)))
        }
        ["accuses", "exporter", vers] => {
            let noms = Envoi::noms(&dossier);
            let e = plisur_client::accuses::exporter(&dossier, std::path::Path::new(vers), &noms, maintenant())?;
            ecrire(&format!(
                "{} accusé(s) de {} envoi(s) exporté(s) dans {}\nÀ vérifier par qui le reçoit : plisur accuses \
                 verifier <dossier>\n",
                e.accuses,
                e.envois,
                e.dossier.display()
            ))
        }
        ["accuses", "verifier", export] => {
            ecrire(&format!("{}\n", plisur_client::accuses::verifier_export(std::path::Path::new(export))?))
        }
        ["accuses", "ranger", jours] => {
            let jours: u32 = jours.parse().map_err(|_| Erreur::new("nombre de jours attendu"))?;
            // Avant de ranger : l'état d'un envoi rangé, et son nom avec lui, part du poste.
            let envois = Envoi::noms(&dossier);
            let r = plisur_client::accuses::ranger(&dossier, jours, maintenant())?;
            let mut t = String::new();
            for id in &r.envois {
                let nom = envois.get(id).map(String::as_str).unwrap_or("?");
                t.push_str(&format!("RANGÉ    envoi {id} ({nom}) : remis, accusés retirés du poste\n"));
            }
            t.push_str(&format!(
                "{} accusé(s) retiré(s) du poste : {} envoi(s) remis depuis plus de {jours} jour(s), {} accusé(s) \
                 d'autres dépôts, {} état(s) d'envoi ; les envois pas encore remis et les accusés refusés restent\n",
                r.accuses,
                r.envois.len(),
                r.autres,
                r.etats
            ));
            ecrire(&t)
        }
        ["accuses"] => {
            let identite = Identite::lire(&dossier)?;
            let mut connexion = connecter(&dossier, &identite)?;
            let r = plisur_client::accuses::relever(&mut connexion, &dossier);
            connexion.fermer();
            let r = r?;
            let envois = Envoi::noms(&dossier);
            let mut t = format!("{} accusé(s) téléchargé(s)\n", r.telecharges);
            for (id, b) in &r.envois {
                let nom = envois.get(id).map(String::as_str).unwrap_or("?");
                match b.remise() {
                    Remise::Complete => t.push_str(&format!(
                        "REMIS    envoi {id} ({nom}) : {} dépôt(s) sur {} remis à {}, accusés signés vérifiés \
                         (maillon {} du journal)\n",
                        b.remis, b.deposes, b.destinataire, b.maillon
                    )),
                    Remise::Coupe => t.push_str(&format!(
                        "COUPÉ    envoi {id} ({nom}) : {} dépôt(s) sur {} remis, mais le manifeste n'est pas parti : \
                         le destinataire ne peut pas encore l'ouvrir (plisur reprendre {id} …)\n",
                        b.remis, b.deposes
                    )),
                    Remise::AutreCompte => t.push_str(&format!(
                        "AILLEURS envoi {id} ({nom}) : l'accusé est au nom du compte {}, pas de celui que vous aviez \
                         choisi ; la remise n'est pas prouvée (demandez à l'administrateur)\n",
                        b.destinataire
                    )),
                    Remise::EnAttente => t.push_str(&format!(
                        "ATTENTE  envoi {id} ({nom}) : {} dépôt(s) sur {} remis ; le facteur n'est pas encore passé, \
                         ou le destinataire ne reçoit plus (demandez à l'administrateur)\n",
                        b.remis, b.deposes
                    )),
                }
                if b.classique {
                    t.push_str(&format!(
                        "ATTENTION envoi {id} : une partie a voyagé par la dérogation D9, sans échange de clés \
                         post-quantique (le fichier, lui, restait chiffré post-quantique)\n"
                    ));
                }
            }
            for id in &r.autres {
                t.push_str(&format!("AUTRE    accusé du dépôt {id} : valide, mais pas un envoi de ce poste\n"));
            }
            for (f, e) in &r.refuses {
                t.push_str(&format!("REFUSÉ   accusé {f} : {e}\n"));
            }
            ecrire(&t)?;
            if r.refuses.is_empty() { Ok(()) } else { Err(Erreur::new("des accusés sont refusés : voir ci-dessus")) }
        }
        ["serveur", "audit"] => {
            use plisur_client::audit::Niveau;
            let s = Serveur::lire(&dossier)?;
            let constats = plisur_client::audit::juger(&plisur_client::audit::auditer(&s.hote, s.port)?);
            let mut t = String::new();
            for (n, texte) in &constats {
                let etiquette = match n {
                    Niveau::Ok => "OK      ",
                    Niveau::Info => "INFO    ",
                    Niveau::Alerte => "ALERTE  ",
                };
                t.push_str(&format!("{etiquette} {texte}\n"));
            }
            ecrire(&t)?;
            let n = constats.iter().filter(|(n, _)| *n == Niveau::Alerte).count();
            if n == 0 {
                Ok(())
            } else {
                Err(Erreur::new(format!(
                    "{n} alerte(s) : {}:{} annonce autre chose que ce que Plisur règle (plisur-admin ssh installer, \
                     puis plisur-admin verifier sur le serveur)",
                    s.hote, s.port
                )))
            }
        }
        ["serveur", "voir"] => {
            let s = Serveur::lire(&dossier)?;
            ecrire(&format!("{}:{}  compte {}  clé d'hôte {}\n", s.hote, s.port, s.compte, s.empreinte))
        }
        ["contact", "ajouter", fichier] => {
            let texte = plisur_client::dossier::lire(std::path::Path::new(fichier))?;
            let carte = Carte::depuis_texte(&texte)?;
            let nom = carte.nom.clone();
            let r = Carnet::ouvrir(&dossier)?.ajouter(carte)?;
            ecrire(&format!("{}\n", r.message(&nom)))
        }
        ["contact", "lister"] => {
            for c in Carnet::ouvrir(&dossier)?.lister()? {
                let etat = match c.etat {
                    Etat::Verifie { .. } => "vérifié",
                    Etat::NonVerifie => "à vérifier",
                    Etat::CleChangee { .. } => "CLÉ CHANGÉE, envoi bloqué",
                };
                ecrire(&format!("{:<32} {:<26} {}\n", c.carte.nom, etat, c.carte.chiffres()))?;
            }
            Ok(())
        }
        ["contact", "numero", nom] => {
            let moi = Identite::lire(&dossier)?.carte()?;
            let numero = Carnet::ouvrir(&dossier)?.numero(nom, &moi)?;
            ecrire(&format!(
                "Numéro de sécurité avec « {nom} » (le même sur son poste) :\n{numero}\nComparez-le avec lui de vive \
                 voix ou en personne, jamais par le même courriel que sa carte.\n"
            ))
        }
        ["contact", "verifier", nom, numero] => {
            let moi = Identite::lire(&dossier)?.carte()?;
            Carnet::ouvrir(&dossier)?.verifier(nom, numero, &moi, maintenant())?;
            ecrire(&format!("Contact « {nom} » vérifié : vous pouvez lui envoyer des fichiers.\n"))
        }
        ["envoyer", contact, fichier, "--vers-dossier", vers] => {
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let mut envoi = Envoi::nouveau(&dossier, &carnet, contact, std::path::Path::new(fichier), maintenant())?;
            let id = envoi.id().to_owned();
            match envoi.poursuivre(&identite, &carnet, &mut DepotDossier::new(std::path::Path::new(vers))?) {
                Ok(b) => ecrire(&bilan(&id, &b)),
                Err(e) => {
                    Err(Erreur::new(format!("{e}\nEnvoi {id} interrompu : plisur reprendre {id} --vers-dossier …")))
                }
            }
        }
        ["envoyer", contact, fichier, "--vers-serveur", compte] => {
            plisur_client::ssh::verifier_compte(compte)?;
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let mut envoi = Envoi::nouveau(&dossier, &carnet, contact, std::path::Path::new(fichier), maintenant())?;
            envoi.vers_compte(compte)?;
            let id = envoi.id().to_owned();
            let reprise = || format!("Envoi {id} interrompu : plisur reprendre {id} --vers-serveur {compte}");
            let mut connexion =
                connecter(&dossier, &identite).map_err(|e| Erreur::new(format!("{e}\n{}", reprise())))?;
            let mut suivi = suivi_console();
            let r = DepotServeur::new(&mut connexion, compte)
                .map(|d| d.noter_dans(&dossier))
                .and_then(|mut d| envoi.poursuivre_suivi(&identite, &carnet, &mut d, &mut suivi));
            connexion.fermer();
            match r {
                Ok(b) => ecrire(&bilan(&id, &b)),
                Err(e) => Err(Erreur::new(format!("{e}\n{}", reprise()))),
            }
        }
        ["reprendre", id] | ["reprendre", id, "--vers-serveur", _] => {
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let mut envoi = Envoi::reprendre(&dossier, id)?;
            // Sans compte donné, celui du début de l'envoi ; donné, il doit être le même.
            let compte = args.get(3).map(|c| (*c).to_owned()).or_else(|| envoi.compte().map(str::to_owned));
            let compte = compte.ok_or_else(|| {
                Erreur::new("compte du destinataire inconnu pour cet envoi : ajoutez --vers-serveur <compte>")
            })?;
            envoi.vers_compte(&compte)?;
            let mut connexion = connecter(&dossier, &identite)?;
            let mut suivi = suivi_console();
            let r = DepotServeur::new(&mut connexion, &compte)
                .map(|d| d.noter_dans(&dossier))
                .and_then(|mut d| envoi.poursuivre_suivi(&identite, &carnet, &mut d, &mut suivi));
            connexion.fermer();
            ecrire(&bilan(id, &r?))
        }
        ["recevoir", "--vers", vers, options @ ..] => {
            let (garder, kit) = options_de_reception(options)?;
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let mut connexion = connecter(&dossier, &identite)?;
            let r = plisur_client::ssh::recevoir_et_ouvrir(
                &mut connexion,
                &identite,
                &carnet,
                &dossier,
                std::path::Path::new(vers),
                garder,
                kit.as_ref(),
            );
            connexion.fermer();
            let r = r?;
            ecrire(&format!(
                "{} fichier(s) téléchargé(s), {} déjà là, dans {}\n",
                r.reception.telecharges,
                r.reception.deja,
                dossier.join(plisur_client::ssh::DOSSIER_BOITE).display()
            ))?;
            ecrire(&texte_ouverture(&r.ouverture))?;
            if !r.ouverture.attentes.is_empty() {
                ecrire(
                    "Si la suite d'un envoi en attente ne doit plus venir : « plisur ecarter <envoi> » le met de côté.\n",
                )?;
            }
            if !r.ouverture.refuses.is_empty() {
                ecrire(
                    "Un refus revient à chaque réception tant que ses fichiers sont là : « plisur ecarter <ce qui est \
                     refusé> » les met de côté, toujours chiffrés (rien n'est détruit).\n",
                )?;
            }
            ecrire(&r.avis.iter().map(|a| format!("AVIS     {a}\n")).collect::<String>())?;
            if !garder {
                ecrire(&format!("{} fichier(s) effacé(s) sur le serveur après ouverture\n", r.effaces))?;
            }
            match r.reception.interrompue {
                Some(e) => Err(Erreur::new(format!("réception interrompue, le reste viendra à la prochaine : {e}"))),
                None => verdict(&r.ouverture),
            }
        }
        ["abandonner", id] => {
            let nom = Envoi::abandonner(&dossier, id)?;
            ecrire(&format!(
                "Envoi {id} ({nom}) abandonné : il ne se reprendra plus. Le fichier d'origine n'est pas touché ; ce \
                 qui est déjà parti reste chiffré, illisible sans la suite.\n"
            ))
        }
        ["ecarter", quoi @ ..] if !quoi.is_empty() => {
            let boite = dossier.join(plisur_client::ssh::DOSSIER_BOITE);
            let noms = plisur_client::ecart::ecarter(&boite, &quoi.join(" "))?;
            ecrire(&format!(
                "{} fichier(s) mis de côté dans {}, toujours chiffrés : {}\n",
                noms.len(),
                boite.join(plisur_client::ecart::DOSSIER_ECARTES).display(),
                noms.join(", ")
            ))
        }
        ["envois"] => {
            let (envois, illisibles) = Envoi::en_cours(&dossier);
            for (id, contact, nom) in envois {
                ecrire(&format!("{id}  pour {contact}  {nom}\n"))?;
            }
            if illisibles == 0 {
                Ok(())
            } else {
                Err(Erreur::new(format!("{illisibles} état(s) d'envoi illisible(s) dans envois/, sauté(s)")))
            }
        }
        ["reprendre", id, "--vers-dossier", vers] => {
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let mut envoi = Envoi::reprendre(&dossier, id)?;
            envoi.vers_dossier()?;
            let b = envoi.poursuivre(&identite, &carnet, &mut DepotDossier::new(std::path::Path::new(vers))?)?;
            ecrire(&bilan(id, &b))
        }
        ["ouvrir", "--depuis", depuis, "--vers", vers, options @ ..] => {
            let (garder, kit) = options_de_reception(options)?;
            if garder {
                return Err(Erreur::new(AIDE));
            }
            let identite = Identite::lire(&dossier)?;
            let carnet = Carnet::ouvrir(&dossier)?;
            let r = plisur_client::ouverture::ouvrir_dossier_avec_kit(
                &identite,
                &carnet,
                std::path::Path::new(depuis),
                std::path::Path::new(vers),
                kit.as_ref(),
            )?;
            let mut texte = texte_ouverture(&r);
            texte.extend(r.avis.iter().map(|a| format!("AVIS     {a}\n")));
            // Comme pour `recevoir` : l'écran Reçus montre aussi ce qui a été ouvert depuis un dossier ; un échec
            // de l'historique ne défait rien de ce qui est ouvert, il est dit.
            if let Err(e) = plisur_client::historique::noter_ouverture(&dossier, &r) {
                texte.push_str(&format!("Historique des reçus pas mis à jour : {e}\n"));
            }
            ecrire(&texte)?;
            verdict(&r)
        }
        _ => Err(Erreur::new(AIDE)),
    }
}

/// `--garder` et `--kit <fichier>`, dans n'importe quel ordre, chacun au plus une fois.
fn options_de_reception(options: &[&str]) -> Result<(bool, Option<plisur_client::kit::Kit>), Erreur> {
    let (mut garder, mut kit) = (false, None);
    let mut i = options.iter();
    while let Some(o) = i.next() {
        match *o {
            "--garder" if !garder => garder = true,
            "--kit" if kit.is_none() => {
                let f = i.next().ok_or_else(|| Erreur::new(AIDE))?;
                kit = Some(plisur_client::kit::Kit::lire(std::path::Path::new(f))?);
            }
            _ => return Err(Erreur::new(AIDE)),
        }
    }
    Ok((garder, kit))
}

/// Connexion au serveur choisi, avec la clé SSH du client (créée la première fois).
fn connecter(dossier: &std::path::Path, identite: &Identite) -> Result<Connexion, Erreur> {
    let serveur = Serveur::lire(dossier)?;
    let cle = plisur_client::ssh::cle_ssh(dossier, identite.nom())?;
    Connexion::connecter(&serveur, &cle)
}

fn texte_ouverture(r: &Ouverture) -> String {
    plisur_client::ouverture::texte(r)
}

fn verdict(r: &Ouverture) -> Result<(), Erreur> {
    if r.refuses.is_empty() {
        Ok(())
    } else {
        Err(Erreur::new("des envois ont été refusés : rien n'en a été écrit"))
    }
}

fn bilan(id: &str, b: &Bilan) -> String {
    let avis = b.avis.as_deref().map(|a| format!("AVIS     {a}\n")).unwrap_or_default();
    format!(
        "Envoi {id} : {} morceau(x) déposé(s) cette fois, {} déjà parti(s), sur {} ; manifeste signé déposé : envoi complet.\n{avis}",
        b.deposes, b.deja, b.total
    )
}

/// Suivi d'un envoi sur la ligne de commande : l'avis « connexion lente » s'écrit dès qu'il apparaît, une fois,
/// sur la sortie d'erreur, pendant que l'envoi continue.
fn suivi_console() -> impl FnMut(&plisur_client::envoi::Avancement) {
    let mut dit = false;
    move |a| {
        if let (false, Some(t)) = (dit, &a.avis) {
            let _ = writeln!(std::io::stderr(), "AVIS     {t}");
            dit = true;
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match executer(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "plisur : {e}");
            ExitCode::FAILURE
        }
    }
}
