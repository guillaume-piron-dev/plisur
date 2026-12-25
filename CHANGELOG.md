# Journal des versions

Ce qui change pour qui installe ou utilise Plisur. Le détail de chaque choix est dans
[`docs/decisions.md`](docs/decisions.md). Les versions suivront [SemVer](https://semver.org/lang/fr/).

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
