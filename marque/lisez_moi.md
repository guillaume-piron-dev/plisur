# Marque Plisur — logos, icônes, palette

Jeu de logos créé le 21/12/2026, redessiné le 23/12/2026 en gardien adulte (le premier, plus enfantin, est dans
l'historique git).

## L'idée

- **Le gardien** : une haute silhouette encapuchonnée, sans visage, debout dans une arche de lumière qui a la forme
  d'un trou de serrure, comme l'illustration du gardien (`communication/gardien/`). C'est le pli gardé ; le fermoir
  doré en forme de serrure, sur la cape, le répète en petit.
- **La constellation** : les étoiles reliées sont les partenaires qui échangent leurs fichiers (le réseau).
- **Inspirations** (images fournies par Guillaume, utilisées comme inspiration, rien n'en est copié) : le médaillon
  rond, la nuit rose et violette, la lune, les personnages encapuchonnés ; les nœuds et liaisons d'une image réseau.

## Fichiers

| Fichier | Usage |
|---|---|
| `svg/plisur_symbole.svg` | symbole principal (médaillon), à partir de 48 px |
| `svg/plisur_horizontal_clair.svg`, `..._sombre.svg` | symbole + nom + accroche, fond clair ou foncé, à partir de 160 px de haut |
| `svg/plisur_nom_clair.svg`, `..._sombre.svg` | version courte, symbole favicon + nom, sans accroche : barre de navigation du site (44 px de haut), petites hauteurs |
| `svg/plisur_mono_nuit.svg`, `..._blanc.svg` | une seule couleur : impression, gravure, tampon |
| `svg/plisur_icone_app.svg` | icône d'application (carré arrondi) |
| `svg/plisur_favicon.svg`, `svg/plisur_favicon_16.svg` | petites tailles (32 px et 16 px) |
| `svg/plisur_banniere_github.svg` | ancienne bannière 1280 × 640 (logo plat) ; l'aperçu de partage du dépôt est désormais celui du Gardien, `communication/gardien/plisur_partage_1280x640.png` |
| `png/` | exports PNG de tout ce qui précède, plusieurs tailles |
| `ico/plisur.ico` | icône Windows (16 à 256 px), intégrée à `plisur-interface.exe` (`crates/plisur_interface/build.rs`) et posée sur le raccourci et dans « Programmes et fonctionnalités » par le MSI |
| `ico/favicon.ico` | favicon (16, 32, 48 px) |
| `generer.py` | refait tous les SVG (`python3 generer.py svg`), textes convertis en tracés |

Les SVG ne dépendent d'aucune police installée : le nom et les textes sont des tracés (Inter, licence OFL).

## Palette « Nuit de Plisur »

| Nom | Code | Rôle |
|---|---|---|
| Nuit | `#1E1538` | textes, fonds sombres |
| Crépuscule | `#43297A` | ciel, accents |
| Lavande | `#8E6CC9` | accents secondaires |
| Rose aube | `#E991B8` | horizon, détails |
| Rose cadre | `#D06C8A` | cadre du médaillon |
| Lune | `#FFF4D6` | lune, étoiles, textes sur fond sombre |
| Menthe | `#78C2B1` | colline |
| Or | `#F2C46D` | fermoir-serrure, puces |

Typographie : Inter Display Bold pour le nom, Inter pour le texte.

## Règles

- Zone de protection : un quart du diamètre du symbole tout autour.
- Symbole détaillé à partir de 48 px à l'écran et 15 mm sur papier ; en dessous, la version favicon.
- Ne pas étirer, recadrer, recolorer la scène, poser le médaillon sur un rose vif, ni ajouter d'effet.
- Le logo horizontal porte une accroche de 40 px pour 420 px de haut : sous 160 px de haut, elle tomberait sous 15 px ;
  prendre alors la version courte (`plisur_nom_*`).

## Lisibilité : la taille vue par l'œil

Une taille en pixels ne dit pas si un texte se lit : ce qui compte est l'angle sous lequel l'œil le voit. Règle suivie
(ANSI/HFES 100) : une capitale couvre au moins **16 minutes d'arc**, mieux 20. Inter a des capitales de 0,73 fois la
taille de la police. On calcule pour l'écran le plus petit où l'image sera vue, à sa distance de lecture :

| Support | Hypothèse | Minimum | Conseillé |
|---|---|---|---|
| Vidéo 16:9 (1920 px) regardée sur un téléphone | 1920 px sur 6,4 cm, à 30 cm | 58 px | 72 px |
| Image ou vidéo verticale de 1080 px de large (Reel, carrousel, story) | 1080 px sur 6,4 cm, à 30 cm | 33 px | 41 px et plus |
| Aperçu social 1280 × 640 (bannière GitHub, lien partagé) | toute la largeur d'un téléphone | 38 px | 48 px |
| Site et client à l'écran | pixels CSS | rien sous 14 px | 16 à 17 px pour le texte courant |

Attention à la bascule écran / papier : les 12 points d'un document Word valent pour la page imprimée (lue à 40 cm) ;
une image réduite à la largeur d'un téléphone ne garde pas ses tailles. C'est pourquoi le carrousel LinkedIn est
dessiné pour le téléphone (`communication/promotion/kit.py`) au lieu d'être tiré de la présentation.

Nom : Plisur, choisi le 23/12/2026 (`docs/22_choix_du_nom.md`) ; « Coffre » était un nom de travail.
