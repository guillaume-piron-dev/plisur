# La série « Gardien »

Le gardien de Plisur : une silhouette encapuchonnée dans une serrure de lumière, sous la lune et une constellation.
Les illustrations de la série « Gardien » viennent d'un tableau de Guillaume, retravaillé avec une IA (Meta AI) puis
retouché par lui. Seule l'illustration retenue est ici, avec ce qui en est tiré ; rien d'autre n'a été copié dans le
dépôt.

**Droits.** Ces images ne sont pas sous la licence du code (AGPL) : elles restent à Guillaume, auteur du tableau
d'origine. Chacun peut copier et redistribuer celles qui font partie de Plisur (icône, fenêtre, installeurs) avec le
programme, sans les modifier. Une version dérivée de Plisur, sous un autre nom ou publiée par quelqu'un d'autre avec des
changements, prend une autre icône : `marque/ico/plisur.ico` et `marque/png/`, dessinés pour le projet, sont sous AGPL
comme le code. Pour tout autre usage, lui demander.

## Le choix (23/12/2026)

La cible : les petites structures qui échangent des fichiers avec leurs partenaires (cabinets comptables,
transport, industrie, santé, administration) et les informaticiens qui les servent. Ce qu'elles doivent ressentir :
calme, sérieux, discrétion ; pas un jeu, pas un film.

| Proposition du dossier | Retenue ? | Pourquoi |
|---|---|---|
| « Rendu » (nuit, or, papier, Retouche plus adulte › Propositions › Rendu) | **oui, image mère** | la plus sobre et la plus soignée ; la serrure de lumière se lit encore à 32 px ; l'or sur la nuit tient le contraste |
| Deux variantes en aplats de la même composition | non | proches du « Rendu », moins fines : rien à gagner à en garder deux |
| Affiches façon film d'animation (« The Garden », « The Garden of Secrets », « Le Gardien… Coming soon ») | non | faux crédits d'affiche (studio, acteurs, réalisateur inventés), autre titre, ton enfantin, imitation d'un style de studio |
| Feutrine, crochet, aquarelle | non | chaleureuses, mais trop douces pour cette cible ; à garder en réserve pour un message communautaire |
| Graffiti | non | hors de la cible |
| « À finir » | non | porte le nom d'une autre marque |

## Ce qui en est tiré (`python3 serie.py`, reproductible à l'identique : mêmes pixels)

| Fichier | Usage |
|---|---|
| `gardien_rendu.webp` | l'illustration retenue, telle que Guillaume l'a finie (1408 × 1760) |
| `gardien_medaillon_1024.png` | le médaillon seul, rond, transparent autour (titre de la présentation, fin de la vidéo) |
| `plisur_partage_1280x640.png` | aperçu de partage (GitHub, liens sur les réseaux) |
| `plisur_banniere_1584x396.png` | bannière LinkedIn ; la photo de profil couvre le bas à gauche, rien d'utile n'y est |
| `plisur_avatar_400.png` | avatar |
| `plisur_gardien.ico` | icône de l'application Windows et de ses installeurs (`python3 icones.py`) : vue resserrée sur la silhouette sous 64 px, médaillon entier au-dessus ; l'icône de la fenêtre et celles du MSIX en viennent aussi |
| `../presentation/heros_carre.png` | le médaillon de la présentation (diapositives 1 et 13) |

Textes de l'aperçu et de la bannière : 46 px et plus (1280 de large) et 52 px et plus (1584 de large), pour rester
lisibles quand l'image est réduite à la largeur d'un téléphone (règle dans `marque/lisez_moi.md`, « Lisibilité »).

Le titre « LE GARDIEN » de l'illustration n'est repris nulle part : le produit s'appelle Plisur. Depuis
le 25/12/2026, le médaillon est aussi le logo du site et l'icône de l'application (choix de Guillaume).

## Tests visuels

- **Contraste** sur le fond de nuit de l'illustration (#090B28) : titre crème 17,6:1, accroche or 11,7:1, phrase
  lavande 10,7:1 (WCAG AA demande 4,5:1).
- **Petites tailles** : l'aperçu de partage reste lisible à 400 px de large (carte sur téléphone) ; à 240 px, seuls le
  nom et l'image se lisent, l'accroche non : acceptable, c'est l'image qui porte. L'avatar se lit dès 32 px (la serrure
  de lumière), à peine à 24 px.
- **Clair et sombre** : sur fond blanc, le médaillon se détache ; sur fond sombre, l'anneau d'or le sépare du fond.
- **Sérieux perçu** : comparé côte à côte aux affiches de film et aux versions feutrine et crochet (non retenues),
  le « Rendu » est le seul qui pourrait figurer dans une présentation à un expert-comptable ou à un DSI.
