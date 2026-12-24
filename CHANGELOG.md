# Journal des versions

Ce qui change pour qui installe ou utilise Plisur. Le détail de chaque choix est dans
[`docs/decisions.md`](docs/decisions.md). Les versions suivront [SemVer](https://semver.org/lang/fr/).

## Non publié

Aucune version n'est encore publiée. Le code de `main` se construit et s'essaie depuis le dépôt
([CONTRIBUTING](CONTRIBUTING.md)).

### Changé
- Un fichier déposé sous un nom temporaire (`.filepart`, `.partial`) n'est jamais remis sans son renommage.
- `cargo xtask paquets` copie les paquets essayés et leurs empreintes dans `target/paquets/`.
- Conteneur : les remises (en JSON) et les alertes sortent dans `docker logs`.

### Corrigé
- Une coupure de courant ou un disque plein pendant une remise ne bloque plus les suivantes.
- La conservation n'efface rien si l'heure du serveur a sauté de plus de sept jours, ou reculé.
