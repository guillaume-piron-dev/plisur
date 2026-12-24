# 10 — Autocontrôle et zéro confiance

Question de Guillaume (21/12/2026) : un système qui vérifie sa propre sécurité de bout en bout, dans l'esprit du
« zéro confiance » ; un tunnel sécurisé avec de multiples contrôles.

## 1. Le principe qui commande tout le reste

**Le vérificateur ne doit pas être le vérifié.** Un serveur compromis peut mentir sur son propre état : un
autocontrôle exécuté par le serveur détecte les dérives, les erreurs de configuration et les accidents, mais pas un
attaquant devenu root. Pour ce cas, les preuves doivent être ancrées **hors du serveur** : chez les clients, sur une
machine de journalisation distincte, dans une sonde externe, et plus tard dans une puce TPM.

## 2. Le zéro confiance appliqué au transfert de fichiers

Le zéro confiance est un modèle (NIST SP 800-207), pas un produit. Ses principes, traduits pour Plisur :

| Principe | Application dans Plisur |
|---|---|
| Ne jamais faire confiance au réseau, même interne | chaque connexion est chiffrée et authentifiée (SSH post-quantique), y compris sur le réseau local du cabinet |
| Vérifier explicitement chaque identité | clés matérielles FIDO2 recommandées ; option **certificats SSH de courte durée** signés par une autorité du cabinet gardée hors ligne (`TrustedUserCAKeys`), révocables (`RevokedKeys`) : une clé volée cesse de servir à l'expiration du certificat |
| Moindre privilège, à chaque requête | un utilisateur système par compte ; chaque ouverture de fichier revérifie la relation « qui peut écrire à qui » ; comptes déposants en écriture seule |
| Supposer la compromission | serveur aveugle (D2) : même compromis, il ne livre que du chiffré ; journaux copiés ailleurs ; accusés détenus par les clients |
| Vérification continue | autocontrôle horaire (§ 4), sonde externe (§ 5), vérifications du client à chaque transfert |

## 3. Le « tunnel à contrôles multiples » : ce que traverse un dépôt

Chaque étape refuse en cas de doute (**échec fermé**) ; aucune ne suppose que la précédente a tout vu.

| # | Contrôle | Qui le fait | En cas d'échec |
|---|---|---|---|
| 1 | Limitation des connexions et des adresses abusives (`MaxStartups`, `PerSourcePenalties`) | OpenSSH | connexion refusée, adresse pénalisée |
| 2 | Échange de clés post-quantique hybride, négociation stricte | OpenSSH + client | négociation impossible |
| 3 | Clé d'hôte du serveur épinglée | client Plisur | arrêt, alerte « serveur inconnu » |
| 4 | Authentification : clé, clé FIDO2 ou certificat valide et non révoqué | OpenSSH | refus |
| 5 | Compte enfermé : `ForceCommand`, ni shell, ni redirection, ni terminal | OpenSSH | refus de toute autre demande |
| 6 | Démarrage de `plisur-sftp` : pas root, Landlock disponible et appliqué, seccomp appliqué (**fait le 21/12**, lot 1.3) | `plisur-sftp` | refus de démarrer |
| 7 | Chaque requête : chemin valide (doc 06, EXG-06), relation autorisée, quota, taille | `plisur-sftp` | erreur SFTP, journalisée |
| 8 | Mode B : fichier déjà chiffré, destinataires uniquement post-quantiques | `plisur-sftp` | refus du dépôt |
| 9 | Fin du dépôt : écriture synchronisée, empreinte du chiffré, manifeste chiffré ; jamais sous un nom temporaire (`.filepart`, `.partial`) | `plisur-sftp` | dépôt annulé, rien de partiel ne reste |
| 10 | Remise : nouvelle vérification de l'en-tête, accusé signé, journal chaîné | `plisur-facteur` | dépôt mis de côté, alerte |
| 11 | Réception : accusé ou signature de l'expéditeur, empreinte du contenu, marquage Mark-of-the-Web | client du destinataire | fichier non écrit, alerte |

## 4. Autocontrôle du serveur (`plisur-admin verifier`)

Lancé au démarrage, puis chaque heure par un minuteur systemd. Contrôles :

1. **Configuration effective d'OpenSSH** (`sshd -T`) comparée à la configuration attendue : algorithmes, méthodes
   d'authentification, blocs `Match` du groupe Plisur.
2. **Version d'OpenSSH** comparée à la version minimale et à une liste de failles connues livrée avec chaque version
   de Plisur. **Versions essayées** (ajouté le 22/12, doc 19 § 7) : distribution, OpenSSH, glibc et niveau de Landlock
   comparés au tableau des essais livré dans le programme ; ce qui n'a jamais été essayé est un avertissement, avec
   l'écart exact. Une mise à jour d'OpenSSH relance `verifier` aussitôt (déclencheur du paquet).
3. **Droits et propriétaires** de `/etc/plisur`, `/srv/plisur`, des binaires (appartenant à root, non modifiables).
4. **Intégrité des binaires Plisur** : empreintes SHA-256 comparées au manifeste signé de la version installée.
5. **Noyau** : version d'ABI Landlock et seccomp disponibles.
6. **Aucun clair sur le disque** : un compte témoin interne dépose un fichier de contenu aléatoire ; le contrôle vérifie
   que ce contenu n'existe nulle part sur le disque et que seul un `.age` a été produit. **Fait le 22/12** : le témoin
   dépose par le vrai stockage de `plisur-sftp`, sur le même disque, dans un dossier caché à côté des comptes que le
   facteur ne parcourt pas ; il reste exactement un contenu et son manifeste, chiffrés `age` pour un destinataire
   ML-KEM ; le contenu n'apparaît dans aucun fichier écrit pendant l'essai sous `/srv/plisur`, `/tmp` et `/var/tmp` ;
   le témoin est effacé ensuite. Un clair trouvé est critique (le service se ferme).
7. **Journal chaîné** intact, et sa tête identique à celle de la copie distante. Après un retrait par la
   conservation (ticket #38), la chaîne part de l'ancre ; un accusé qui cite un maillon retiré est une faute.
   **Heure du serveur** (ajouté le 22/12, ticket #35, doc 19 § 3) : plausible, sans recul depuis la dernière remise,
   synchronisée ; jamais critique, une heure fausse ne ferme pas le service.
8. **Espace disque, quotas, clés** (expiration de la clé de signature des accusés). **Clé des accusés** (ajouté le
   22/12, ticket #34) : lisible, hybride Ed25519 + ML-DSA-65, accordée à sa partie publique (critique sinon : le
   facteur ne remet plus rien), changée dans l'année (`plisur-admin facteur rotation`). **Durées de conservation**
   (ajouté le 22/12, ticket #38) : réglages lisibles et `plisur-conservation.timer` actif, sinon avertissement (rien
   n'est effacé : ce n'est pas un danger). **Administrateurs** (ajouté le 22/12, constat C14) : chaque membre du
   groupe d'administration au mot de passe verrouillé, et un groupe où personne ne peut se connecter, sont signalés
   (avertissement : la console reste).

Résultat :

- un **bulletin de santé signé** déposé dans la vue de chaque compte (`/etat/bulletin`), affiché par le client ;
- en cas d'échec **critique** (mot de passe réactivé, algorithme faible, binaire modifié, journal altéré) : `plisur-admin`
  ferme le service au groupe Plisur avec la directive `RefuseConnection` d'OpenSSH (≥ 9.9) dans le bloc `Match`, et
  alerte l'administrateur. Il ne « répare » jamais en silence.
- l'**alerte** (ajoutée le 22/12, ticket #33 ; `verifier --alerter`, lancé ainsi chaque heure par le paquet) passe par
  ce qui existe déjà sur le serveur, sans rien ouvrir sur le réseau : le journal système (syslog local, gravité
  « crit ») et un courriel à root par la messagerie locale (`/usr/sbin/sendmail`) si elle est installée ; une même
  situation (les mêmes contrôles en échec) n'est signalée qu'une fois par jour (`/var/lib/plisur/alerte`).
- pour la supervision (ajouté le 22/12, tickets #39 et #40) : `verifier --json` rend le même bulletin en un
  document JSON (`plisur-verifier v1`), avec le même code de sortie (0, 1 ou 2) ; `verifier --syslog` envoie chaque
  constat au syslog local, que l'agent du SIEM relaie ; `plisur-admin journal exporter [--depuis <n>]` rend le
  journal en lignes JSON (`plisur-journal v1`), sans nom de fichier ni empreinte du contenu, et refuse un journal
  altéré.

État au 21/12/2026 (`crates/plisur_admin/src/verifier.rs`) : les contrôles 1, 2, 3, 5, 7 et 8 sont faits ; 4 (manifeste
signé) arrive avec le paquet, 6 (témoin) fait le 22/12 ; le bulletin les annonce « INFO » au lieu de les taire. Le
contrôle 7 vérifie la chaîne du journal puis rapproche chaque accusé signé de son maillon : un journal réécrit en
entier, chaîne comprise, se voit par les accusés gardés chez les déposants (lot 1.6). La copie distante du journal
reste à faire ; son plan, écrit le 23/12 (EXG-17, code dans la fenêtre de compilation du soir) :

- **Envoyer** : `plisur-admin journal exporter --syslog` envoie au syslog local chaque maillon pas encore envoyé (ligne
  `plisur-journal v1` déjà existante : numéro, heure, empreinte du maillon, comptes, taille ; ni nom ni empreinte du
  contenu), en notant dans `/var/lib/plisur/journal_envoye` le dernier numéro envoyé. Une unité à part,
  `plisur-journal-copie.service` (minuterie horaire, après la tournée du facteur ; `PrivateNetwork=yes`, socket locale
  seulement), et pas l'unité de `verifier` : celle-ci finit en échec dès un avertissement, et la copie ne doit pas
  en dépendre. Plisur n'ouvre toujours rien sur le réseau : c'est le relais syslog ou l'agent du SIEM déjà en place
  qui porte la copie vers une autre machine (guide de l'administrateur : une ligne de rsyslog). Au plus 5 000
  maillons par passage (#58) : journald écarte par défaut au-delà de 10 000 messages en 30 s par service, et un gros
  retard (premier envoi après une mise à jour) s'écoule ainsi en plusieurs passages, sans rien perdre.
- **Comparer** : `plisur-admin journal verifier --copie <fichier>` relit des lignes `plisur-journal v1` rendues par
  cette autre machine et les rapproche du journal : même numéro, même empreinte. Une empreinte qui diffère dit un
  journal réécrit à partir de ce numéro ; un numéro absent du journal sans avoir été retiré par la conservation
  (ancre plus loin) dit une suppression ; une copie qui s'arrête bien avant le journal dit un envoi en panne ; des
  numéros absents de la copie entre son premier et son dernier maillon disent des lignes perdues en route (#58).
  Après la restauration d'une sauvegarde plus ancienne que la copie (#59), une marque de restauration envoyée avant
  les maillons coupe la copie en deux époques, mais seulement si l'administrateur confirme l'heure de la restauration
  (`--restauration <heure>`) : une marque seule ne prouve rien, celui qui réécrit le journal pourrait en envoyer une.
- **Prouver** : tests de la comparaison (réécriture entière avec chaîne recalculée, ligne retirée, conservation,
  copie en retard) ; dans le banc, un journal réécrit en entier par root après envoi, vu par `--copie`. Le contrôle 3 vérifie aussi les espaces (0710) et les boîtes (2770) au groupe du facteur. La fermeture réécrit `sshd_config` (fermé, validé par `sshd -t`) après avoir gardé la
configuration trouvée et écrit les raisons dans `/etc/plisur/fermeture.txt` ; `plisur-admin rouvrir` refuse tant
qu'un contrôle reste critique. Codes de sortie : 0 si tout est conforme, 1 s'il y a des avertissements, 2 si un contrôle est critique.

## 5. Contrôles ancrés hors du serveur

| Ancre | Ce qu'elle prouve | Phase |
|---|---|---|
| Client Plisur | clé d'hôte épinglée ; chaque accusé reçu est vérifié et conservé avec la tête du journal annoncée : deux clients qui comparent leurs accusés détectent un journal réécrit | 2 |
| Copie distante du journal (syslog vers une autre machine) | un attaquant root ne peut pas effacer ses traces sans laisser de trou visible | 1 |
| **Sonde externe** (petite machine ou poste du cabinet ; `sonde/`, faite le 23/12, essayée par le banc : `essai_sonde.sh`) | toutes les heures, depuis l'extérieur : audit des algorithmes proposés (outil `ssh-audit`), dépôt témoin chiffré pour une clé qui n'existe que sur la sonde, retrait et déchiffrement ; alerte si quoi que ce soit change | 4 |
| **TPM et attestation à distance** | bulletin de santé signé par une clé liée au TPM qui n'existe que si la chaîne de démarrage et les binaires mesurés sont ceux attendus ; un serveur modifié ne peut plus produire de bulletin valide | après la v1 |

## 6. Ce qu'on ne fera pas

- Pas de « détection d'anomalies par IA » vendue comme une garantie.
- Pas de correction automatique silencieuse : un autocontrôle qui modifie la configuration devient lui-même une
  surface d'attaque. On ferme et on alerte.
- Pas de bulletin de santé présenté comme une preuve absolue : il dit ce que le serveur affirme ; seules les ancres
  du § 5 tiennent face à un serveur compromis.

## 7. Exigences ajoutées

Reprises dans `06_exigences_de_securite.md` : EXG-24 à EXG-28.
