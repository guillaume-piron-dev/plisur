# Journal des versions

Ce qui change pour qui installe ou utilise Plisur. Le détail de chaque choix est dans
[`docs/decisions.md`](docs/decisions.md). Les versions suivront [SemVer](https://semver.org/lang/fr/).

## 0.9.1, version stable

« Stable » : celle à installer, à la place de la 0.9.0. Elle n'est **pas auditée** par un tiers : gardez une autre copie de ce
que vous y mettez, et pas de vrais documents confidentiels avant la 1.0. Elle se met à jour par-dessus la 0.9.0, sans perdre
identité, contacts, reçus ni coffre.

Un premier utilisateur, sur un poste sans outils de développement, n'a pas pu finir la mise en route de la 0.9.0 : elle
demandait un serveur, et rien à l'écran ne disait où aller sans lui. Cette version refait ce parcours.

### Ajouté
- **Mon coffre** : garder des fichiers chiffrés sur son poste, sans serveur, sans contact et sans terminal. On glisse un
  fichier (ou « Choisir des fichiers… »), il est chiffré, relu et comparé à l'original ; la liste, « Ouvrir »,
  « Enregistrer une copie dans… », « Retirer du coffre… ». Aucun format nouveau : un coffre est fait d'envois signés que
  l'on s'adresse, et son kit de récupération le reprend sur un autre poste.
- Mon coffre se tient **comme un explorateur de fichiers** : plusieurs fichiers à la fois (Ctrl, Maj, Ctrl+A), menu au clic
  droit, copier, couper et coller, avec l'Explorateur de Windows dans les deux sens ; **dossiers** à créer, importer
  entiers, renommer et déplacer, à la souris aussi ; tri par nom, date ou taille ; aperçu d'un texte, à sélectionner et à
  copier, sans rien écrire en clair. Les dossiers et les noms donnés sont chiffrés et signés comme le reste ; le kit les
  reprend avec les fichiers.
- Un **fichier de connexion** : `plisur-admin compte connexion <nom> --adresse <hôte>` écrit tout ce que le client demande
  (adresse, port, compte, empreinte, clé des accusés). Le client le lit (bouton, glisser, `plisur serveur importer`) et
  n'enregistre rien avant que l'empreinte, dite de vive voix, ait été comparée.
- Un **accueil** à deux cartes : Mon coffre, ou Échanger (les onglets d'avant).
- « Choisir… » ouvre la fenêtre de choix du système partout où il fallait taper un chemin (sous Linux, celle du bureau :
  `xdg-desktop-portal` ou `zenity`).
- Installeur Windows : une icône sur le bureau, et Plisur s'ouvre à la fin de l'installation (pas lors d'un déploiement
  silencieux).
- `plisur --version` ; nom, version et éditeur dans les propriétés des quatre programmes Windows.

### Changé
- La mise en route tient en deux étapes : votre nom, puis la copie du kit. Choisir sa clé USB suffit : la copie y est
  écrite, relue et vérifiée. Le serveur ne se demande plus que dans Échanger, avec un bouton « Je n'ai pas de serveur ».
- « Clé et récupération » n'est plus un onglet : c'est une page, depuis l'accueil.
- Échanger, sans serveur, explique ce qu'il faut et qui le donne, au lieu de montrer des champs que rien ne peut remplir ;
  « Envoyer » dit ce qui manque tant qu'il est gris.
- Une seule fenêtre par dossier du client : un second lancement ramène celle qui est ouverte.

### Corrigé
- Un message d'erreur restait affiché sur tous les onglets : il reste là où il a été dit.
- Un envoi fait dans un dossier était dit « déposé sur le serveur ».
- Un fichier reçu puis déplacé ou effacé restait « Nouveau » : il est dit « Absent ».
- L'aide de `plisur ouvrir` ne disait pas l'option `--kit`.

## 0.9.0, première version à essayer

La même chose que la candidate rc2 ci-dessous, avec trois défauts du client corrigés. Elle reste **à essayer** : aucun
audit extérieur, ne lui confiez pas de vrais documents avant la 1.0. Une installation de la rc2 se met à jour par-dessus,
sans perdre identité, contacts ni reçus.

### Corrigé depuis la 0.9.0-rc2
- Client : sur un petit écran (1280 × 720 points, par exemple), la fenêtre s'ouvrait en partie derrière la barre des
  tâches, avec les messages d'état écrits en bas. Elle se place et se réduit pour tenir à l'écran.
- Client : dans les quatre listes, un lecteur d'écran dit maintenant la position (« 2 sur 5 ») et n'annonce plus
  « liste » deux fois. Vérifié avec NVDA 2026.3.1 sur la liste des contacts, et par un test pour les quatre.
- Client : dans Reçus et Accusés, les avertissements d'une ligne (sans protection post-quantique, sans signature, peut
  lancer un programme, envoyé longtemps avant) sont lus avec elle par un lecteur d'écran ; ils n'étaient qu'à l'écran.

## 0.9.0-rc2, candidate

Première version à essayer, avant tout audit extérieur : ne lui confiez pas de vrais documents. Elle sert à trouver ce
qui manque avant la 1.0 ; dites-le dans un ticket, une faille en
[signalement privé](SECURITY.md).

### Ce qu'elle contient
- Serveur SFTP pour OpenSSH 10 (Debian 13, Ubuntu 26.04, Fedora 43, ou image de conteneur) : chaque fichier est chiffré
  pour son destinataire dès sa réception, échange de clés post-quantique exigé, programmes enfermés par le noyau.
- Client pour Windows et Linux : fenêtre et ligne de commande, accusés de réception signés, contacts vérifiés.
- Administration : comptes, relations, dérogations datées, sauvegarde, journal chaîné, autocontrôle.

### Ce qu'il faut savoir
- Aucun audit extérieur. Un attaquant qui tient déjà le serveur peut lire les dépôts simples (mode A) qui arrivent pendant
  ce temps ([modèle de menaces](docs/03_modele_de_menaces.md)).
- Le client macOS se construit et passe ses tests, mais personne ne l'a essayé sur un vrai Mac : il n'est pas livré.
- L'installeur Windows n'a pas de signature Authenticode : Windows affichera un avertissement. Vérifiez `SHA256SUMS`
  ([guide de l'administrateur, § 2](docs/guides/guide_administrateur.md)).

La 0.9.0-rc1 (25/12/2026) n'a pas été publiée : même contenu, avec une ancienne icône. Son étiquette reste comme trace.

## Avant la candidate

Ce qui a changé depuis la publication du code, le 24/12/2026.

### Ajouté
- Client : de l'installation au premier fichier sans terminal (mise en route guidée, onglet Serveur, relève avec un kit de
  récupération) ; `plisur identite exporter` écrit les deux fichiers à remettre à l'administrateur.
- Changer les clés d'un compte sans éditeur : `plisur-admin compte cle-ssh` et `compte destinataires` (poste perdu).
- Un plafond par compte de ce qui attend, à l'envoi et à la réception (`plisur-admin compte quota`, 50 Gio par défaut),
  64 sessions en même temps par compte, et une réserve de place sur la partition.

### Changé
- Un fichier déposé sous un nom temporaire (`.filepart`, `.partial`) n'est jamais remis sans son renommage.
- `cargo xtask paquets` copie les paquets essayés et leurs empreintes dans `target/paquets/`.
- Conteneur : les remises (en JSON) et les alertes sortent dans `docker logs`.

### Corrigé
- Une coupure de courant ou un disque plein pendant une remise ne bloque plus les suivantes.
- La conservation n'efface rien si l'heure du serveur a sauté de plus de sept jours, ou reculé.
