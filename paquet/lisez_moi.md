# Paquets de Plisur : `.deb` et `.rpm`

`cargo xtask paquets` construit les deux à partir des mêmes programmes, dans des conteneurs, puis les installe et les
essaie sur trois systèmes propres : Debian 13, Ubuntu 26.04 et Fedora 43 (17 vérifications chacun, 51 en tout). Une fois essayés, ils sont copiés avec leurs empreintes
(`SHA256SUMS`) dans `target/paquets/` ; la suite est au § 2 du guide de l'administrateur.

## Debian et Ubuntu

`sh paquet/construire.sh <dossier des binaires> <dossier de sortie> [version]` construit `plisur_<version>_amd64.deb`
à partir de `plisur-admin`, `plisur-sftp` et `plisur-facteur` compilés en release. La version vient de
`crates/plisur_admin/Cargo.toml` si elle n'est pas donnée ; la version minimale de la glibc est lue dans les binaires
eux-mêmes.

| Dans le paquet | Où |
|---|---|
| `plisur-admin` | `/usr/sbin/` |
| `plisur-sftp` (shell de connexion des comptes, D8), `plisur-facteur` | `/usr/libexec/plisur/` |
| `plisur-facteur.service` + `.timer` (tournée chaque minute, service durci : sans réseau, système en lecture seule, clé passée par `LoadCredential`) | `/usr/lib/systemd/system/` |
| `plisur-verifier.service` + `.timer` (autocontrôle au démarrage puis chaque heure, doc 10 § 4) | idem |
| `plisur-conservation.service` + `.timer` (durées de conservation chaque jour ; sous l'UID du facteur, durci comme la tournée) | idem |
| `plisur-journal-copie.service` + `.timer` (chaque heure : les maillons pas encore envoyés vers le syslog local, que le relais syslog porte vers une autre machine ; EXG-17, doc 10 § 4) | idem |
| `plisur-sshd-compat.service` : instance de la dérogation D9, **livrée désactivée** (`plisur-admin derogation activer`) | idem |

À l'installation (`postinst`) : groupes `plisur-comptes` et `plisur-facteur`, utilisateur système `plisur-facteur`,
dossiers `/etc/plisur`, `/srv/plisur/comptes`, `/var/lib/plisur`, clé des accusés (`plisur-admin facteur preparer`) si
elle manque, minuterie du facteur activée. **La configuration d'OpenSSH n'est jamais touchée par le paquet** :
`plisur-admin ssh installer` l'écrit, la fait valider par `sshd -t`, puis active la minuterie de `verifier`. Activée
plus tôt, cette minuterie jugerait la configuration d'origine du serveur et fermerait le service. Avant
`ssh installer`, chaque administrateur qui se connecte par clé seule doit avoir un mot de passe actif ou `*`
(`usermod -p '*' <nom>`) : avec `UsePAM no`, OpenSSH refuse un compte verrouillé (`!`), même avec sa clé ;
`ssh installer` refuse sans rien changer si plus aucun administrateur ne pourrait se reconnecter (constat C14).

À une mise à jour (`postinst configure` avec la version précédente, `%post` du `.rpm` à partir de la deuxième
installation) : `plisur-admin migrer` met les comptes au format de la nouvelle version (espaces, boîtes, dépôts en
attente lisibles par le facteur), sans rien effacer ; une réinstallation de la même version n'y trouve rien à faire,
ce que l'essai vérifie.

Avant l'installation (`preinst`, `%pre` du `.rpm`, doc 19 § 7) : refus clair sous le noyau 5.13, ou si le système dit
Landlock inactif (`/sys/kernel/security/lsm`), au lieu d'installer un service qui refuserait toutes les sessions.
Quand OpenSSH change (déclencheur dpkg sur `/usr/sbin/sshd`, `%triggerin` sur `openssh-server`) : si Plisur est branché
sur OpenSSH, `verifier` tourne aussitôt, sans attendre l'heure suivante.

Au retrait (`remove`, `purge`) : les minuteries sont arrêtées ; **aucune donnée n'est effacée** (comptes, clés,
journal, fichiers déposés), ni les utilisateurs. Effacer reste une décision de l'administrateur.

## Fedora

`sh paquet/construire_rpm.sh <dossier des binaires> <dossier de sortie> [version]`, dans un système de la famille
Fedora (`rpmbuild`, installé s'il manque), construit `plisur-<version>-1.<distribution>.x86_64.rpm` depuis
`paquet/rpm/plisur.spec` : mêmes fichiers, mêmes emplacements, mêmes scripts que le paquet Debian (`%pre` pour les
groupes et l'utilisateur, `%post` pour les dossiers et la clé des accusés, rien d'effacé au retrait).

Le paquet exige OpenSSH 10.0 ou plus récent, comme le `.deb` (D1) : depuis la 10.0, l'authentification, seule partie
exposée avant toute preuve d'identité, tourne dans un binaire à part (`sshd-auth`). AlmaLinux et RHEL 9 et 10 livrent
OpenSSH 9.9 : Plisur y fonctionne (essai du 22/12, `banc/essais/essai_openssh_9_9.sh` : configuration acceptée, dépôt
en `mlkem768x25519-sha256`, fermeture par `RefuseConnection`), mais sans cette séparation. Pour eux, l'image de
conteneur (`conteneur/`, OpenSSH 10 dedans), en attendant qu'ils passent à OpenSSH 10.

Le service OpenSSH s'appelle `ssh` sous Debian et Ubuntu, `sshd` sous Fedora : `plisur-admin` recharge celui qui
existe, et l'autocontrôle (`plisur-verifier.service`) se place après l'un ou l'autre.

## Essai

`banc/essais/essai_paquet.sh`, sur chaque système propre : installation avec ses dépendances, droits, unités validées
par `systemd-analyze`, niveau d'exposition du facteur, `plisur-admin ssh installer`, dépôt réel par SFTP et tournée du
facteur, réinstallation, retrait (et purge sous Debian) sans perte de données. SELinux en mode strict ne s'essaie
pas dans un conteneur : il l'a été sur une vraie Fedora 44 (machine virtuelle neuve, `banc/machine.ps1`, 24/12),
port déclaré par `semanage` compris (guide de l'administrateur, § 4).

Versions officielles : compilées dans Debian 13 (glibc 2.41, plus ancienne que celles de Fedora 43 et d'Ubuntu 26.04 :
les binaires y tournent tels quels), puis signées, par la chaîne de publication.
