# Plisur en conteneur

Pour tout Linux qui a Docker ou Podman, quelle que soit sa distribution (doc 19 § 6). Le noyau de la machine doit
avoir Landlock (Linux 5.13 ou plus récent) : sans lui, `plisur-admin ssh installer` refuse, et dit pourquoi
(constat C10).

```sh
docker build -f conteneur/Dockerfile -t plisur-serveur .
docker run -d --name plisur -p 22:22 \
  --cap-drop ALL --security-opt no-new-privileges \
  --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER --cap-add FSETID --cap-add SETUID --cap-add SETGID \
  --cap-add SYS_CHROOT --cap-add NET_BIND_SERVICE --cap-add KILL --cap-add AUDIT_WRITE \
  -v plisur_ssh:/etc/ssh -v plisur_config:/etc/plisur -v plisur_comptes:/srv/plisur -v plisur_journal:/var/lib/plisur \
  plisur-serveur
docker logs plisur          # empreinte de la clé d'hôte, à publier à vos partenaires
docker exec plisur plisur-admin ssh installer   # d'abord, aussitôt après le premier démarrage
docker exec plisur plisur-admin compte creer …
```

- **Le port de l'hôte.** `-p 22:22` suppose que l'OpenSSH de l'hôte écoute ailleurs. Sinon, publier Plisur sur un
  autre port (`-p 2022:22`) : les partenaires ajoutent alors `-P 2022` à `sftp`, ou `Port 2022` à leur
  configuration SSH. Essayé ainsi sur une Fedora 44 neuve, SELinux strict.
- **Podman** : la même commande, `podman` à la place de `docker`, en root (essayé le 23/12 : Podman 5.8 sur
  Fedora 44, SELinux strict ; Landlock et seccomp appliqués sous le profil seccomp de Podman, dépôt remis,
  conservation, autocontrôle sans avertissement, clés gardées au redémarrage, aucun refus SELinux ;
  `banc/essais/essai_machine_conteneur.sh`, 14/14). Les volumes nommés reçoivent leur étiquette SELinux d'eux-mêmes.

- **Aucune clé dans l'image.** La clé d'hôte SSH et la clé des accusés naissent au premier démarrage, dans les
  volumes de ce serveur ; elles y restent d'un redémarrage et d'une mise à jour de l'image à l'autre. Deux serveurs
  lancés depuis la même image ont des clés différentes (vérifié par `cargo xtask conteneur`).
- **Les volumes sont le serveur** : configuration, comptes, fichiers déposés (chiffrés), journal. Les sauvegarder.
- **Dix capacités, rien de plus** (liste ci-dessus, essayée par `cargo xtask conteneur`). `FSETID` est nécessaire :
  sans elle, le noyau retire en silence le bit setgid des boîtes de relation et le facteur ne peut plus lire les
  dépôts ; `plisur-admin relation ajouter` le détecte et refuse en le disant.
- **Dans le conteneur** : OpenSSH, le facteur chaque minute sous son propre UID, `verifier` chaque heure, les durées
  de conservation (`/etc/plisur/conservation.txt`) au premier tour puis chaque jour, sous l'UID du facteur.
- **Surveiller depuis l'hôte** : le conteneur n'a pas de journal système, tout sort par `docker logs`. Chaque remise
  y est une ligne JSON (`"evenement":"remise"`, sans nom ni empreinte de fichier) : faites-les suivre vers une autre
  machine par le pilote de journaux de Docker ou votre collecteur, c'est la copie du journal hors du serveur. Une
  ligne qui commence par `ALERTE` demande une action : autocontrôle critique, tournée du facteur ou conservation en
  échec. Après un arrêt brutal, une remise peut sortir deux fois, avec le même numéro.
- **Dérogation D9** (accès sans post-quantique, compte par compte, désactivée par défaut) : publier aussi son port au
  lancement (`-p 2222:2222`), puis `docker exec plisur plisur-admin derogation activer --port 2222` et
  `docker restart plisur` (la seconde instance démarre avec le conteneur dès que la dérogation est déclarée) ;
  `plisur-admin compte compat <compte> oui` pour chaque compte autorisé.
- **Essai de bout en bout** : `cargo xtask conteneur` construit l'image, vérifie qu'elle ne contient aucune clé, lance
  deux serveurs, crée des comptes, dépose un fichier depuis un autre conteneur, attend la remise du facteur, déchiffre,
  vérifie que les durées de conservation sont appliquées, relance le serveur et vérifie que ses clés n'ont pas
  changé, puis le remplace par un conteneur neuf sur les mêmes volumes, comme une mise à jour de l'image : mêmes
  comptes, mêmes UID, mêmes clés, dépôt accepté (23 vérifications).
- **Mise à jour de l'image** : retirer l'ancien conteneur, relancer la même commande sur les mêmes volumes. Le
  nouveau conteneur n'a pas les utilisateurs des comptes (`/etc/passwd` est dans l'image) : au démarrage,
  `plisur-admin migrer` les recrée avec l'UID que garde chaque espace, et son bilan est dans `docker logs`. Les
  identifiants du facteur et du groupe des comptes sont fixés dans l'image (996 et 997), pour qu'une image reconstruite
  sur une Debian plus récente lise encore les volumes.
