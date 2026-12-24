# Relecture de sécurité par un agent d'IA séparé : client Coffre

Relu le 23/12/2026, en lecture seule, sur l'état `cbf770c` du dépôt : `crates/coffre_client` (tous les modules et
les trois binaires `coffre`, `coffre-agent`, `coffre-mcp`), `crates/coffre_dpapi`, `crates/coffre_interface`
(`src/` et `ui/coffre.slint`). Repères : docs 03 (menaces), 05 (cryptographie), 06 (exigences), `docs/decisions.md`.

**Méthode et limites.** Lecture ligne à ligne. Les crates ne se compilent pas ici (dépendances absentes, pas de réseau).
Deux constats sont donc aussi vérifiés par une **reproduction à l'identique de la logique de chemins**, en Rust sans
dépendance, dans un dossier de travail hors du dépôt (`envoi_traverse.rs`, `noms.rs`). Les fonctions y sont recopiées telles quelles depuis
le dépôt. Le code interne de `russh`, `russh-sftp` et `age` n'a pas été relu, faute des sources.

« Confirmé » : le défaut se lit dans le code et le scénario va jusqu'au bout. « Plausible » : le défaut se lit dans le code,
mais l'effet dépend de quelque chose hors du code relu (système, application tierce, comportement d'une dépendance).

Attaquants, ceux du doc 03 :
- A2 : un compte qui a le droit de déposer chez la victime (`relations/<compte>.txt`), en mode A ou B ;
- A3 : le serveur compromis ;
- « contact vérifié » : un correspondant dont la victime a vérifié la carte, ou quiconque a volé sa clé de signature.

Bilan : **0 critique, 2 hautes, 4 moyennes, 8 basses.**

---

## H1 — Haute (confirmé) : un identifiant d'envoi choisi par l'expéditeur fait effacer ou écraser n'importe quel fichier du poste

**Où.**
- Le champ `envoi` n'est jamais validé :
  - à la lecture du manifeste signé, `ouverture.rs:238` (`champ("envoi")`, seule la fin de ligne est refusée) ;
  - à la lecture de l'en-tête d'un morceau, `ouverture.rs:159`.
  L'expéditeur légitime en tire 32 chiffres hexadécimaux (`envoi.rs:285-288`), mais le destinataire ne vérifie jamais
  cette forme.
- Le champ sert ensuite de chemin, tel quel :
  - `marque()` fait `depuis.join(".en_cours").join(id)` (`ouverture.rs:572-574`). Avec `Path::join`, un `id`
    absolu remplace tout le chemin ; sous Windows, un `id` commençant par `\` ou `C:\` aussi.
  - `deja_pose()` lit ce chemin et **l'efface** (`ouverture.rs:579-583` et `:592`) : le fichier est en UTF-8 et ses
    deux premières lignes ne désignent pas de fichiers existants.
  - `poser()` **écrase** ce chemin par renommage, avec deux lignes de texte (`ouverture.rs:602`, via
    `dossier::ecrire_prive`).
  - `ranger_ouverts()` **l'efface** ensuite (`ssh.rs:528` → `effacer_marque`, `ouverture.rs:639-641`).
  - Le fichier temporaire est `vers.join(".{envoi}.ouverture")` (`ouverture.rs:555`) : il est créé hors de `vers`, et un
    fichier existant à cet endroit est effacé au passage (`:557`).

**Scénario.** Un contact vérifié envoie un fichier ordinaire dont le manifeste signé et les morceaux portent
`envoi: /../../../../../../../../home/bob/Documents/these.docx`. La signature est bonne et `pour` est juste :
- `assembler` écrit le clair dans `/home/bob/Documents/these.docx.ouverture` ;
- `poser` remplace `these.docx` par deux lignes de chemins ;
- le rangement l'efface.

Un fichier texte quelconque (`.txt`, `authorized_keys`, code source) est même effacé dès la lecture de la « marque ».

Tout se fait sans geste de l'utilisateur, avec `coffre-agent`, avec l'outil `recevoir` de `coffre-mcp` et avec le bouton
« Relever » de l'interface. L'identifiant dépasse 128 caractères : la ligne de l'historique devient illisible
(`historique.rs:88`) et l'envoi disparaît de l'écran Reçus. La trace s'efface d'elle-même.

**Vérification.** `un dossier de travail/envoi_traverse.rs`, qui recopie `marque`, `deja_pose`, `poser`, `effacer_marque` et
`ecrire_prive`. Sortie :
- `…/victime/these.docx existe encore : false` ;
- `…/victime/notes.txt existe encore : false`.

**Correction.**
- Refuser tout `envoi` qui n'a pas exactement 32 caractères hexadécimaux minuscules, dans `lire_manifeste` et dans
  `entete_morceau`. Ajouter un test pour chaque forme (`/`, `\`, `..`, chemin absolu, `C:`).
- Ne construire un chemin qu'à partir d'un identifiant validé.
- Garder les marques dans le dossier privé du client, pas dans `depuis` (voir M4).
- À la relecture d'une marque, exiger que `final_.parent() == vers` et que le temporaire soit exactement le nom
  attendu. Sinon : refus, sans rien renommer ni effacer.

---

## H2 — Haute (confirmé) : un fichier reçu est lu en entier en mémoire (jusqu'à 64 Gio), et la réception entière s'arrête

**Où.**
- `Connexion::lire` accumule tout le fichier dans un `Vec` avant de l'écrire (`ssh.rs:319-341`). La seule borne est
  la taille annoncée, plafonnée à `TAILLE_MAX_RECU = 64 Gio` (`ssh.rs:408`, `:417`, `:435`).
- Le serveur accepte par défaut 10 Gio par fichier (`coffre_admin/src/compte.rs:32`).
- `recevoir_et_ouvrir` télécharge **tout**, puis ouvre (`ssh.rs:475-476`).

**Scénario.**
- Côté A2 : un correspondant dépose en mode A, par WinSCP, un fichier de 8 Gio. Rien d'anormal : c'est permis.
- Côté A3 : le serveur annonce 60 Gio et les envoie.
- Chez le destinataire, `coffre`, `coffre-agent`, `coffre-mcp` ou l'interface réservent 8, puis 16 Gio
  (doublement du `Vec`). L'allocation échoue (le processus s'arrête net), ou le poste se met à paginer et gèle.

L'arrêt survient pendant `recevoir`, avant toute ouverture : **plus aucun fichier n'est ouvert**, même ceux déjà
téléchargés. L'agent recommence à chaque tournée. Un fichier légitime de quelques Gio est donc impossible à recevoir sur
un poste ordinaire. EXG-16 n'est pas tenue côté client (« lecture bornée »).

**Correction.**
- Écrire le flux SFTP par blocs dans un temporaire de la boîte : compter les octets, refuser au-delà de la taille
  annoncée, `sync_all`, puis renommer, comme `ecrire_prive` le fait déjà en une fois.
- Faire de chaque fichier une étape indépendante : un échec n'empêche pas d'ouvrir les autres.

---

## M1 — Moyenne (confirmé) : un vieil envoi signé, redéposé par le serveur, est rouvert comme neuf

**Où.**
- La seule protection contre une seconde ouverture est le nom de fichier donné par le serveur
  (`ssh.rs:421`, dossier `ouverts/`).
- La marque `.en_cours/<envoi>` n'existe que pendant une ouverture coupée (`ouverture.rs:548-551`). Elle est effacée
  au rangement (`ssh.rs:528`).
- `cree_le`, pourtant signé, n'est ni contrôlé ni montré (`envoi.rs:142-143` ; l'interface affiche la date
  d'**ouverture**, `coffre_interface/src/lib.rs:202`).
- `docs/decisions.md:83` a écarté la liste des envois ouverts, pour une autre raison.

**Scénario (A3).** Le serveur garde une copie des `<id>.age` d'un envoi d'Alice (il les conserve 30 jours par défaut).
Des mois plus tard, il les redépose sous de nouveaux noms aléatoires. Le client les télécharge et les ouvre : signature
d'Alice valide, `pour` juste. Il écrit `RIB (2).pdf` et ajoute à l'historique « de Alice, signature vérifiée, ouvert
aujourd'hui ». L'utilisateur ne peut pas savoir que c'est une ancienne version : ancien RIB, ancien contrat, facture déjà
payée.

C'est M-08 (fichier falsifié, A3) par la fraîcheur plutôt que par le contenu.

**Correction.**
- Garder, dans le dossier privé, l'ensemble des couples (empreinte de l'expéditeur, `envoi`) déjà ouverts. L'identifiant
  est signé : c'est sûr.
- Refuser une nouvelle ouverture, ou au moins l'afficher « DÉJÀ REÇU le … ».
- Montrer « envoyé le `cree_le` » à côté de « ouvert le ». Avertir si l'écart est grand.

---

## M2 — Moyenne (confirmé) : des textes d'expéditeur ou du serveur passent bruts dans les comptes rendus (terminal, journal de l'agent, IA, fenêtre)

**Où.**
- Les comptes rendus collent des textes non neutralisés : `ouverture::texte` (`ouverture.rs:313-344`), les lignes
  `OUVERT` et `REFUSÉ` de l'agent (`agent.rs:244`, `:247`, écrites dans `journal.txt` **et** sur la sortie standard),
  le résultat de l'outil `recevoir` donné à l'IA (`serveur_mcp.rs:265`) et le message de l'interface
  (`coffre_interface/src/lib.rs:320-322`).
- Ces textes viennent de :
  - `envoi` d'un manifeste **non vérifié** : la ligne `REFUSÉ` est ajoutée après l'échec de la recherche du contact ou
    de la signature (`ouverture.rs:475` ; le champ peut faire jusqu'à 8 Mio, `TAILLE_MAX_MANIFESTE`) ;
  - `envoi` de l'en-tête d'un morceau, jamais signé à lui seul : il apparaît en `ATTENTE envoi … incomplet`
    (`ouverture.rs:478`) ;
  - `deposant` du manifeste du serveur, jamais validé (`ouverture.rs:97`, `:111`, puis `:488`, jusqu'à 64 Kio).
- Ces chaînes ne refusent que `\n`. Elles acceptent `ESC`, `\r`, U+202E, U+2028.

**Scénarios.**
- A2, sans rien signer : un dépôt mode A dont le clair commence par `coffre-morceau v1\nenvoi: …` ou
  `coffre-envoi v1\nenvoi: …`. Le serveur le chiffre pour la victime. Le client le prend pour un morceau ou un
  manifeste et recopie le texte choisi.
  - Avec `\r\x1b[2K` puis `OUVERT …/virement.pdf (2048 octets), de Banque X, signature vérifiée` puis `\x1b[8m`, un
    terminal (`coffre recevoir`, `tail -f journal.txt`) affiche une fausse ligne d'envoi signé.
  - Avec `coffre-mcp`, le même texte arrive dans le contexte de l'IA, avec des consignes. C'est bien le début du
    **contenu** déposé qui revient à l'IA, alors que `mcp.rs:11` dit « Le contenu d'un fichier reçu n'est jamais rendu
    à l'agent ».
  - Le dépôt n'est jamais ouvert ni effacé : il revient à chaque relève.
- A3 : `deposant: Cabinet Martin\r…` transforme « dépôt mode A, non signé » en ligne d'envoi signé. Dans l'interface,
  `\u{202e}` retourne le texte de la ligne « de … ».

**Correction.**
- Dans `lire_manifeste_serveur`, valider `deposant` (et `destinataire`) avec `compte_valide`.
- Ne rien recopier d'un manifeste ou d'un morceau non vérifié. Écrire « manifeste refusé (fichier `<nom de la boîte>`) »
  plutôt que son `envoi`.
- Passer tout texte venu d'ailleurs par `mcp::visible` dans `texte()` et dans le journal de l'agent. Le borner, par
  exemple à 128 caractères.
- Côté IA, mettre les champs venus de l'extérieur entre délimiteurs, comme le fait `classement`.

---

## M3 — Moyenne (confirmé) : le kit de récupération reste en clair sur le disque à côté de l'identité protégée par DPAPI

**Où.**
- `Kit::ecrire` utilise `ecrire_prive` (`kit.rs:299-301`), là où l'identité passe par `ecrire_secret`
  (`identite.rs:99`).
- Tout envoi est chiffré aussi pour le kit (`carte.rs:97-103`, `envoi.rs:430`). Le kit ouvre donc **tout** ce que le
  poste a reçu.
- Le dossier par défaut sous Windows est `%APPDATA%\Coffre` (`dossier.rs:115`), c'est-à-dire le profil itinérant.
- Rien n'efface le kit ; seul un avertissement le signale (`diagnostic.rs:89-95` ; message de l'interface,
  `lib.rs:474-476`).

**Scénario (A8, M-16).** Un poste volé, une sauvegarde du profil ou un profil itinérant copié sur un serveur de
domaine. DPAPI protège `identite.txt`, mais `kit_de_recuperation.txt`, juste à côté, se lit tel quel et ouvre tous les
fichiers reçus, sur ce poste comme dans les sauvegardes du serveur. Le cas est courant : l'utilisateur qui « garde le
fichier pour l'imprimer plus tard ».

**Correction.**
- Ne jamais poser le kit en clair dans le dossier du client. Choisir l'une des voies :
  - le protéger par DPAPI comme l'identité, et ne le sortir en clair que sur demande, vers un chemin choisi (clé USB,
    impression) ;
  - ou le montrer une seule fois, sans l'écrire.
- Si le fichier existe, `Identite::lire` pourrait refuser de continuer sans confirmation.

---

## M4 — Moyenne (confirmé) : `coffre ouvrir --depuis <dossier partagé>` croit les marques et les dépôts « mode A » que n'importe qui y écrit

**Où.**
- Les marques sont lues dans le dossier **source** : `depuis/.en_cours/<id>` (`ouverture.rs:572`).
- `deja_pose` renomme le « temporaire » cité dans la marque vers le « final » cité, sans contrôle
  (`ouverture.rs:585-590`).
- Pour un dépôt mode A, l'identifiant est le nom du fichier (`ouverture.rs:480-485`).
- Le manifeste « du serveur » n'est authentifié par rien : c'est un fichier age chiffré pour la carte publique du
  destinataire.
- Le mode dossier sert explicitement aux clés USB et aux partages (`envoi.rs:71`, `main.rs:371-387`).

**Scénario.** Quelqu'un qui peut écrire dans le partage ou sur la clé, sans aucune signature, y pose trois fichiers :
- `X.age`, chiffré pour la carte de Bob ;
- `X.manifeste.age`, avec `mode: A`, nom et empreinte cohérents, et `deposant` au choix ;
- `.en_cours/X`, contenant `C:\…\Startup\outil.exe` puis `C:\Users\bob\Documents\Coffre - reçus\outil.exe`.

Quand Bob lance `coffre ouvrir --depuis E:\ --vers …`, son client déplace un fichier de son poste vers un chemin
quelconque du même volume (dossier de démarrage, par exemple). Il annonce aussi `OUVERT <chemin quelconque>
déposé par le compte <au choix>`. La partie 3 de `un dossier de travail/envoi_traverse.rs` montre le déplacement.

Hors du serveur, le « mode A » se fabrique par n'importe qui, avec n'importe quel compte annoncé.

**Correction.**
- Marques dans le dossier privé du client, au contenu validé (voir H1).
- En mode dossier, refuser le mode A, ou le présenter comme « origine inconnue ».

---

## B1 — Basse (confirmé ; effet plausible) : la liste des caractères trompeurs a des trous, et les fichiers que l'Explorateur interprète passent

**Où.** `nom.rs:9-15` et `:18-38`. La même liste est utilisée côté serveur.

**Constat.** `un dossier de travail/noms.rs` (copie exacte des deux fonctions) accepte :
- U+00AD (trait d'union conditionnel) et U+034F ;
- U+115F, U+3164 (remplisseurs hangûl, invisibles), U+180E ;
- les sélecteurs de variante U+FE00-FE0F et U+E0100-E01EF ;
- `facture.pdf` suivi de 200 espaces ou de 40 U+3164, puis `.exe` : l'extension sort de la colonne de l'Explorateur ;
- `desktop.ini`, `*.library-ms`, `*.searchConnector-ms`, `*.url`, `*.scf`, `*.lnk`.

**Scénario.** Un dépôt mode A (A2) ou un contact dépose dans le dossier de l'agent ou dans `Documents\Coffre - reçus`
un `.library-ms` ou un `.url` dont l'icône pointe vers `\\attaquant\…`. L'Explorateur peut alors fuiter l'empreinte NTLM
au simple affichage du dossier (classe CVE-2025-24054 et CVE-2025-33053). Le Mark-of-the-Web atténue sans garantir.

**Correction.**
- Compléter la liste (catégorie Unicode Cf entière, plus les remplisseurs hangûl).
- Refuser plus de 2 espaces consécutifs.
- Suffixer ou refuser les types interprétés par l'interpréteur de commandes (`.lnk`, `.url`, `.library-ms`,
  `.searchConnector-ms`, `.scf`, `desktop.ini`, `.desktop`, `.command`).

## B2 — Basse (confirmé) : pas de « quarantaine » sous macOS, et pas de Mark-of-the-Web sur une ouverture reprise

**Où.**
- `marquer_venu_d_internet` ne fait rien hors de Windows (`ouverture.rs:610-619`). macOS a l'équivalent,
  `com.apple.quarantine`, et Gatekeeper ne contrôle pas un `.app`, un `.command` ou un `.pkg` sans lui. Le client est
  pourtant annoncé pour macOS.
- Sous Windows, la marque est posée juste **après** l'écriture de la marque de reprise (`:602-603`). Si le client
  s'arrête entre les deux, `deja_pose` renomme le temporaire sans Mark-of-the-Web (`:588-590`).

**Correction.**
- Poser l'attribut étendu `com.apple.quarantine` sous macOS.
- Poser le Mark-of-the-Web avant d'écrire la marque de reprise, ou de nouveau dans `deja_pose`.

## B3 — Basse (confirmé) : noms du serveur qui entrent en collision avec ceux du client ; un seul mauvais nom arrête toute la réception

**Où.**
- `recevoir` rend `Err` au premier nom refusé (`ssh.rs:417-419`) : rien de ce qui suit n'est reçu.
- Un nom `ouverts` ou `.en_cours`, permis par `nom_de_fichier_valide`, écrit un **fichier** là où le client attend son
  dossier (`ssh.rs:420-439`). Ensuite, `ranger_ouverts` et `poser` échouent toujours (`dossier::preparer`) : plus
  rien n'est rangé, ouvert ni effacé.
- Un fichier reçu dont le nom commence par `.` reste à jamais dans `agent/a_controler` (`agent.rs:266`), alors que le
  journal le dit ouvert et que le serveur l'efface.

**Correction.**
- Refuser côté client les noms qui commencent par `.` et les noms réservés (`ouverts`).
- Sauter un fichier fautif au lieu d'arrêter la réception, et le dire.

## B4 — Basse (confirmé ; demande de l'ingénierie sociale) : une même clé peut porter plusieurs noms de contact

**Où.**
- `Carnet::ajouter` ne regarde que le nom (`carnet.rs:404-420`).
- À l'ouverture, le premier contact dont l'empreinte correspond, dans l'ordre alphabétique, donne le nom affiché et
  l'état (`ouverture.rs:515`).
- `nom_valide` laisse passer les sosies (`Аlice` avec un A cyrillique, `texte.rs:332-337`).

**Scénario.** Mallory, vérifiée, fait ajouter sa propre clé sous le nom « Banque X ». Le numéro de sécurité est
**identique** à celui de Mallory. Si Bob le compare avec la mauvaise personne, les fichiers de Mallory s'affichent
« de Banque X, signature vérifiée ».

**Correction.**
- À l'ajout, signaler une carte dont l'empreinte est déjà connue sous un autre nom, et la refuser par défaut.
- Avertir sur les noms à écritures mêlées.

## B5 — Basse (confirmé) : `coffre-mcp`, le compte de dépôt choisi par l'IA n'est lié à rien

**Où.**
- `compte` est libre (`serveur_mcp.rs:164-171`) ; la question le montre seulement (`mcp.rs:313-323`).
- `depots.txt` ne garde pas le destinataire (`accuses.rs:63-77`) : un accusé « remis à mallory » ne se distingue pas
  d'un accusé juste (`accuses.rs:317`).

**Scénario.** Une IA manipulée (voir M2) fait confirmer un envoi au bon contact, mais vers le compte d'un tiers. Le tiers
reçoit un chiffré illisible et le vrai destinataire rien. La personne voit un compte qu'elle ne sait pas juger.

**Correction.**
- Garder le compte de chaque contact dans le carnet et refuser un autre compte. À défaut, montrer « compte habituel :
  … » dans la question.
- Noter le destinataire dans `depots.txt` et le comparer à celui de l'accusé.

## B6 — Basse (confirmé) : noms de fichiers d'origine dans les journaux

**Où.** `agent.rs:244`, `:247`, `:281`, `:286` : le chemin complet du fichier ouvert, son nom d'origine et l'expéditeur
vont dans `agent/journal.txt` et sur la sortie standard. C'est contraire à la règle 3 de `CLAUDE.md` (« nom de fichier
d'origine dans un journal ») et à l'esprit de M-10. Le message d'erreur mode A (`ouverture.rs:659`) recopie aussi le nom
d'origine.

**Correction.** Journaliser l'identifiant d'envoi et une empreinte, pas le nom. Garder le nom dans
`historique_recus.txt` seulement, qui sert l'écran.

## B7 — Basse (confirmé) : après une rotation, une ancienne clé du facteur vaut pour n'importe quel maillon

**Où.** `accuses.rs:54-60`, `:216`, `:306`. Les clés connues ne portent ni date ni dernier maillon. La règle du doc 05
(« un accusé de l'ancienne clé pour un maillon plus récent est tenu pour un faux ») n'est pas appliquée côté client.

**Scénario.** La clé d'avant a fuité, ce qui est souvent la raison même de la rotation (sauvegarde volée, M-19). Les
accusés fabriqués avec elle sont acceptés comme preuves de remise, à condition d'arriver dans `/accuses` ou dans le
dossier local.

**Correction.** Enregistrer avec chaque ancienne clé son dernier maillon, tel que `coffre-admin` le publie, et refuser
au-delà.

## B8 — Basse (plausible) : « jamais d'écrasement » n'est pas garanti en cas d'écriture concurrente

**Où.**
- `nom_libre` teste, puis `rename` remplace (`ouverture.rs:280-292`, puis `:604`, `:589`).
- Même chose dans `deposer` de l'agent (`agent.rs:171-172`, `:179`).

**Scénario.** Dans un dossier lu et écrit par un logiciel métier, ou avec deux clients sur le même `--vers`, un fichier
créé entre le test et le renommage est remplacé.

**Correction.** Renommer sans remplacement :
- `renameat2(RENAME_NOREPLACE)` ou `link` puis `unlink` sous Unix ;
- `MoveFileExW` sans `MOVEFILE_REPLACE_EXISTING` sous Windows ;
- en cas d'échec, reprendre au nom libre suivant.

---

## Relu sans constat

- **SSH** (`ssh.rs`) :
  - seuls `mlkem768x25519-sha256`, Ed25519, ChaCha20-Poly1305 et AES-256-GCM sont proposés, sans compression ;
  - certificats d'hôte refusés (`Ok(false)`) ;
  - empreinte SHA-256 comparée avant l'authentification, sans confiance au premier usage ; `serveur.txt` relu sous
    forme canonique ;
  - délais sur chaque requête ;
  - la sonde `audit` ne s'authentifie pas et borne ses lectures.
- **Signature** : Ed25519 (`verify_strict`) **et** ML-DSA-65 exigées toutes deux, avec séparation de domaine
  (`coffre_signature`).
- **Mode B** :
  - expéditeur retrouvé par l'empreinte, puis vérification avec **sa** clé ;
  - contrôle de `pour` ;
  - empreinte, numéro, total et taille de chaque morceau ;
  - empreinte et taille totales ;
  - nom d'origine validé ;
  - un seul morceau en mémoire (64 Mio au plus) ;
  - rien n'est posé avant la fin des vérifications.
- **Mode A** : déchiffré en flux, taille bornée, empreinte comparée (dans le cadre de confiance du serveur, voir M4).
- **Lectures strictes et canoniques** : manifeste, carte (seule la fin de ligne Windows et le BOM sont tolérés),
  contact, identité, kit, état d'envoi, historique, accusés v1 et v2 (repli vers v1 refusé pour une clé hybride).
- **Tailles bornées** : en-têtes (512 octets), manifestes (8 Mio), manifestes du serveur (64 Kio), accusés, fichiers
  du client (64 Kio et 4 Mio), lignes MCP (1 Mio), réponses de l'IA (1 Mio).
- **Aucun `unwrap`, `expect` ni `panic!`** hors des modules de test (relevé par recherche) ; `pour_le_fuzzing`
  n'existe que sous `cfg(fuzzing)`.
- **Écriture des fichiers** : atomique (voisin, puis `rename`), 0600 et 0700 sous Unix, liens symboliques refusés à la
  lecture, identité jamais écrasée.
- **DPAPI** :
  - portée de l'utilisateur, sans invite, entropie de domaine ;
  - sortie copiée en mémoire effacée, puis effacée et libérée une seule fois ;
  - identité et clé SSH jamais écrites en clair sous Windows.
- **Mark-of-the-Web** sous Windows, posé sur le temporaire avant le renommage (copie entre volumes de l'agent comprise,
  `CopyFileExW` copiant les flux).
- **Agent** :
  - antivirus lancé sans interpréteur de commandes, le fichier passé en chemin complet, rien ne passe sans contrôle ;
  - classement par une IA locale seulement (bouclage), réponse limitée à la liste donnée, contenu entre balises
    neutralisées.
- **MCP** :
  - confirmation par `elicitation`, avec le même identifiant, `accept` et un vrai booléen ; sans capacité de
    formulaire, aucun envoi ;
  - annulation ou fermeture valent un non ;
  - la copie est faite avant la question, et c'est elle qui part ;
  - dossiers d'envoi et de réception séparés et hors du dossier du client ;
  - noms avec chemin et liens symboliques refusés ;
  - journal des actions nettoyé (`propre`).
- **Interface** : n'ouvre ni n'exécute rien de ce qui est reçu ; avertissements « sans signature » et « D9 » affichés
  sur une ligne à part.

## Non vérifié faute des sources des dépendances

- Bornes de `russh-sftp` sur `read_dir`, pour un serveur qui rendrait une liste sans fin.
- Bornes de `age` sur la taille d'un en-tête hostile.
- Vérification de la clé d'hôte par `russh` à chaque renouvellement de clés.
