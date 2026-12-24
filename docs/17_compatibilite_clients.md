# 17 — Compatibilité des clients SFTP (lot 1.8)

Mesuré le 21/12/2026 dans la nuit, contre un vrai serveur Plisur :

- OpenSSH 10.0p2 de Debian 13, configuré par `plisur-admin ssh generer` ;
- `plisur-sftp` enfermé (lot 1.3) ;
- comptes `dupont` (déposant) et `cabinet` (destinataire).

Chaque client dépose un fichier différent avec ses **réglages par défaut**. Le serveur déchiffre ensuite chaque dépôt avec la clé de `cabinet` et compare le résultat à l'original, octet par octet, avec l'empreinte du manifeste.

Pour rejouer l'essai : `banc\compat.ps1`. Il écrit ses résultats bruts dans `banc\resultats\compat\resultats.txt`, que git ne suit pas : chacun refait la mesure chez lui ; le tableau ci-dessous en est le relevé.

## Pourquoi des clients échouent

Par défaut, Plisur n'accepte que les échanges de clés **post-quantiques hybrides** : `mlkem768x25519-sha256` et `sntrup761x25519-sha512` (ou son ancien nom `sntrup761x25519-sha512@openssh.com`, le seul que connaissent certains OpenSSH 9.x, comme celui d'Ubuntu 24.04 : `ssh -Q kex` le dit) (doc 05, décision D9). Une session SSH protégée seulement par un échange classique pourrait être enregistrée aujourd'hui et déchiffrée plus tard (« store now, decrypt later »).

Une dérogation est prévue (D9, Q4), désactivée par défaut, ouverte par l'administrateur, compte par compte :

- une seconde instance de `sshd` sur un port séparé, qui accepte aussi `curve25519-sha256` ;
- chaque dépôt arrivé par là est marqué « transport classique ».

**Réalisée le 22/12** (#44) : `plisur-admin derogation activer --port 2222`, puis `plisur-admin compte compat <compte> oui` pour chaque compte concerné ; avant la connexion, le client affiche une bannière qui dit, en français et en anglais, que la connexion n'est pas protégée contre un ordinateur quantique. Une seconde instance est nécessaire parce qu'OpenSSH ne permet pas de régler `KexAlgorithms` compte par compte : l'échange de clés a lieu avant que le compte soit connu (doc 04 § 4). Essayé au banc (`banc/essais/essai_derogation.sh`, 10 vérifications) avec un client limité à `curve25519-sha256`, comme l'OpenSSH 9.5 livré avec Windows : refusé sur le port principal, refusé sur le port de la dérogation tant que son compte n'est pas autorisé, accepté ensuite, dépôt marqué au journal, dans l'accusé et dans le manifeste ; une fermeture le refuse aussi.

Tous les échecs ci-dessous sont des refus à l'échange de clés : le client ne connaît aucun des deux algorithmes post-quantiques. Aucun n'est un défaut de `plisur-sftp`. Le cas de l'OpenSSH livré avec Windows était déjà consigné au constat C2 (doc 11) ; il est confirmé ici sur un dépôt réel.

## Résultats

| Client | Version essayée | Résultat | Échange négocié ou raison du refus | Fichier déchiffré à l'identique |
|---|---|---|---|---|
| OpenSSH `sftp` (Linux) | 10.0p2 (Debian 13) | ✅ | `mlkem768x25519-sha256` | oui (3 Mo) |
| `lftp` | 4.9.2 (Debian 13), par le `ssh` du système | ✅ | celui d'OpenSSH | oui (3 Mo) |
| WinSCP (Windows), réglages par défaut | 6.7.2 portable | ✅ | NTRU Prime / Curve25519 (`sntrup761x25519-sha512`), son premier choix | oui (3 Mo et 50 ko) |
| OpenSSH de Microsoft, version GitHub (`sftp.exe`) | 10.4p1 (Win32-OpenSSH) | ✅ | `mlkem768x25519-sha256` | oui (3 Mo) |
| `rclone`, binaire officiel | 1.76.1 | ✅ | (Go récent) | oui (3 Mo) |
| OpenSSH `sftp` de Debian 12 | 9.2p1 | ✅ | `sntrup761x25519-sha512` | dépôt accepté (`cargo xtask conteneur`, 23/12) |
| OpenSSH `sftp` d'Ubuntu 24.04 | 9.6p1 | ✅ | `sntrup761x25519-sha512@openssh.com` | dépôt accepté (`cargo xtask conteneur`, 23/12) |
| **OpenSSH livré avec Windows** (`C:\Windows\System32\OpenSSH`) | 9.5p2 | ❌ | compilé sans aucun échange post-quantique (`ssh -Q kex` n'en liste aucun) | — |
| `rclone` de Debian 13 | 1.60.1 | ❌ | bibliothèque SSH de Go trop ancienne | — |
| `curl` (libssh2) | 8.14.1, libssh2 1.11.1 | ❌ | « Unable to exchange encryption keys » | — |
| `paramiko` (Python) | 3.5.1 | ❌ | « no acceptable kex algorithm » | — |
| `asyncssh` (Python) | 2.20.0, sans liboqs | ❌ | propose seulement des échanges classiques (son mode post-quantique exige liboqs, absente des paquets de Debian 13) | — |
| FileZilla | — | non mesuré | Son site refuse le téléchargement automatisé, et l'essai demande l'interface graphique. La demande d'échange post-quantique est encore ouverte chez FileZilla (ticket #13143), donc un refus est probable. | — |

Ce que la vue de Plisur a accepté sans réglage particulier :

- l'envoi en plusieurs requêtes en vol (OpenSSH, rclone) ;
- l'horodatage demandé après l'envoi par WinSCP (`SETSTAT`), qui va dans le manifeste ;
- la vérification de taille de rclone.

Deux points à connaître, documentés en tête de `crates/plisur_sftp/src/session.rs` :

- **Noms temporaires.** Un fichier en `.filepart` (WinSCP) ou `.partial` (rclone) n'est remis qu'après son renommage.
  S'il ne l'est jamais (transfert interrompu), il est abandonné à la fin de la session. Un fichier dont le vrai nom
  finit ainsi ne peut donc pas être envoyé tel quel : le renommer avant.
- **`sftp` d'OpenSSH écrit directement sous le nom final.** Interrompu par Ctrl-C, il referme le fichier comme s'il
  était complet : le serveur ne peut pas faire la différence, et le morceau part. Effacer le fichier (`rm`) avant de
  quitter la session, ou déposer sous un nom en `.partial` puis le renommer (`put a.pdf a.pdf.partial`, puis
  `rename a.pdf.partial a.pdf`).

## Ce qu'on conseille aux clients

- **Windows, à la souris** : WinSCP 6.5 ou plus récent, sans aucun réglage.
- **Windows, en ligne de commande ou en script** : l'OpenSSH livré avec Windows ne suffit pas (version 9.5 sans post-quantique). Il faut installer l'OpenSSH de Microsoft publié sur GitHub (PowerShell/Win32-OpenSSH, version 10 ou plus), ou bien utiliser `WinSCP.com` en mode script.
- **Linux et serveurs** : OpenSSH 9.0 ou plus récent (`sftp -b`), ou `lftp`, qui passe par lui.
- **Synchronisation** : rclone **récent**, en binaire officiel ; celui de Debian 13 est trop ancien.
- **Scripts Python** : appeler `sftp -b` d'OpenSSH. `paramiko` ne sait pas faire d'échange post-quantique. `asyncssh` le peut avec liboqs installée à part, mais ce n'est pas mesuré ici.
- **Logiciels métier sur libssh2** (curl, beaucoup d'outils PHP et .NET) : non compatibles tant que libssh2 n'a pas d'échange post-quantique. Ces logiciels passent par le client Plisur (phase 2), ou par un script qui appelle OpenSSH.
- **En dernier recours** : la dérogation D9 sur le port séparé, pour un compte précis, en sachant que ses dépôts sont marqués « transport classique ».
- **Administrer le serveur depuis Windows** (constat C13) : l'OpenSSH livré avec Windows ne peut pas non plus se connecter pour l'administration, une fois OpenSSH branché par `plisur-admin ssh installer`. Avant de le brancher, prévoir OpenSSH 10 de Microsoft (PowerShell/Win32-OpenSSH, binaire signé, fonctionne sans installation), PuTTY 0.83 ou plus récent, ou WinSCP ; ou garder une console sur le serveur. Essayé le 22/12 avec OpenSSH 10.4 de Microsoft vers une machine Debian 13.

Les guides reprennent ces conseils : [guide du partenaire](guides/guide_partenaire.md) § 1 et § 6.

## Reste à mesurer

- **FileZilla** : à l'écran, quand Guillaume ou un poste de test l'aura installé.
- **macOS** : l'OpenSSH livré avec le système. Les versions 9.x proposent `sntrup761x25519-sha512`, ce qui devrait suffire, mais rien n'est mesuré ici.
- **Cyberduck** et les clients mobiles.
- Les **liaisons distantes réelles**, hors du poste : elles ne dépendent pas de Plisur, et restent à faire (tickets ouverts).

## Sources

- Historique des versions de WinSCP : ML-KEM depuis la 6.5 (cœur SSH de PuTTY 0.83).
- Ticket FileZilla #13143, « Status of post-quantum key exchange » (trac.filezilla-project.org).
- Page OpenSSH sur la cryptographie post-quantique (openssh.org/pq.html) : le défaut est `mlkem768x25519-sha256` depuis OpenSSH 10.0.
- Versions mesurées directement : sortie de chaque client, dans `banc\resultats\compat\`.
