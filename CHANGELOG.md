# Journal des versions

Ce qui change pour qui installe ou utilise Plisur. Le détail de chaque choix est dans
[`docs/decisions.md`](docs/decisions.md). Les versions suivront [SemVer](https://semver.org/lang/fr/).

## Non publié

Aucune version n'est encore publiée. Le code de `main` se construit et s'essaie depuis le dépôt
([CONTRIBUTING](CONTRIBUTING.md)).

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
