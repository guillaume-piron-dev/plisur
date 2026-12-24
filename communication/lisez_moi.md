# Communication Plisur : présentation et vidéo

Plisur est un logiciel libre qui ne se vend pas (décision de Guillaume, 22/12/2026) : ni prix, ni devis, ni édition
payante, ici comme sur le site (`site/`). Rien ici n'est publié ni envoyé : ce qui part au nom de Guillaume part après
un « oui » de sa part sur le texte exact.

## Contenu

| Fichier | Quoi |
|---|---|
| `plisur_presentation.pptx` | 13 diapositives (16:9), la présentation orale dans les notes de chaque diapositive, la vidéo en diapositive 2 ; non versionnée (13 Mo), refaite par `presentation/deck.js` |
| `plisur_video_40s.mp4` | vidéo de 41 s, 1920 × 1080, 30 i/s, son stéréo ; non versionnée (trop lourde pour Git) |
| `video/montage.py` | toute la vidéo, en 2D, à partir de l'illustration du gardien (`gardien/gardien_rendu.webp`) : la constellation, les fichiers qui entrent dans le fermoir, le problème, le terminal du banc, le nom ; encodage par scène |
| `video/son.py` | bande son synthétisée : nappe d'accords, clochettes, cliquetis ; aucune musique sous droits |
| `video/terminal_banc.py` | image du terminal à partir de la vraie sortie du banc (poste de développement, 24/12/2026, commit 311d23b) |
| `video/montage_vertical.py` | la même vidéo en vertical (1080 × 1920) pour les Reels et les stories : mêmes scènes, mêmes durées, même son ; le banc réduit au nom de chaque vérification |
| `promotion/kit.py` | images du kit de lancement (#27) : carrousel Instagram 4:5, carrousel LinkedIn de 8 pages au même format, dessiné pour le téléphone (rien sous 36 px) ; les textes qui les accompagnent partent au nom de Guillaume, qui les publie lui-même |
| `presentation/deck.js` | générateur de la présentation (pptxgenjs) |
| `gardien/` | la série « Gardien » : l'illustration retenue et ce qui en est tiré (médaillon, aperçu de partage, bannière, avatar), tests visuels ; `gardien/lisez_moi.md` |

Refaire la présentation, sans PowerPoint, depuis `presentation/` :
`node deck.js ../plisur_presentation.pptx ../plisur_video_40s.mp4` (pptxgenjs, react-icons, sharp).

Refaire la vidéo (environ 2 min sur deux cœurs, sans GPU ; Python 3, OpenCV, Pillow, NumPy, SciPy, ffmpeg, polices
Inter) : `python3 video/montage.py <sortie>`, puis dans `<sortie>` : `python3 <communication>/video/son.py son.wav`,
`ffmpeg -f concat -safe 0 -i scenes.txt -c copy muet.mp4` et
`ffmpeg -i muet.mp4 -i son.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -shortest plisur_video_40s.mp4`.
L'affiche de la vidéo dans la présentation (`presentation/affiche_video.png`) est l'image à 38 s.
L'ancienne vidéo 3D (Blender, le premier gardien) est dans l'historique git, avant le 23/12/2026.

## « De la V1 au gardien » (23/12/2026)

`de_la_v1_au_gardien.mp4` (49 s, 1920 × 1080, 30 i/s ; non versionnée) montre le passage du premier gardien au
gardien redessiné : un extrait de la vidéo 3D du 21/12, le nouveau gardien modelé pas à pas dans Blender 5.0, son rendu
final, puis l'illustration découpée et posée en profondeur. Tout est refait par des scripts :

1. `video/redesign_blender.py` (Blender 5.0, carte graphique) : modelage dans la vue de travail (`--atelier 1 720`),
   rendu final Cycles (`--final 721 840`), aux couleurs de `marque/generer.py`, rendu « Standard » ;
2. `video/decouper.py <illustration> <dossier>` : découpe `gardien/gardien_rendu.webp` en calques (fond sans le
   cadre, arche, gardien, premier plan, cadre) ;
3. `video/diorama_blender.py -- --calques <dossier> --rendu 1 180` : les calques posés à des profondeurs différentes ;
4. `video/montage_redesign.py <v1.mp4> <atelier.mp4> <final.mp4> <diorama.mp4> <illustration> <sortie.mp4>` : cartons,
   étapes, fin et son.

## La présentation orale

Vingt minutes et dix de questions, pour un public qui échange des fichiers avec des partenaires : une
réunion d'informaticiens, un club d'entreprises, un salon. Les notes de chaque diapositive sont le texte à dire ; les
crochets sont pour l'orateur seulement.

| Diapositive | Minutes | Ce qu'il faut que la personne retienne |
|---|---|---|
| 1. Plisur | 1 | une phrase : vos partenaires déposent, seul le destinataire peut lire |
| 2. La vidéo | 1 | l'idée en images ; ne rien dire pendant |
| 3. La même porte | 2 | ses fichiers arrivent par un serveur ouvert sur Internet, qui les garde |
| 4. Serveur piraté | 2 | les attaques passent par une faille du logiciel, et le serveur pouvait lire les fichiers |
| 5. Pourquoi maintenant | 2 | NIS 2 (loi Résilience), les attaques, le post-quantique ; jamais « conforme » |
| 6. Seul le destinataire peut lire | 2 | trois rôles : déposer, chiffrer sans garder de clé, lire sur son poste |
| 7. Les partenaires | 1,5 | ils ne changent rien |
| 8. De votre côté | 1,5 | fichiers reçus et accusés signés ; l'image est une maquette, l'application existe |
| 9. Sans adjectifs | 2 | ce qui est fait et vérifié au banc |
| 10. Vérifiez | 1,5 | une preuve rejouable, pas une promesse |
| 11. Libre, et à vous | 1,5 | rien à payer ; versions signées, provenance attestée |
| 12. Où en est Plisur | 1,5 | l'état exact, y compris ce qui n'est pas fait |
| 13. Essayez-le | 1 | un serveur d'essai, le banc chez soi, des retours |

## Questions qu'on nous posera

**« Mes partenaires devront-ils changer d'outil ? »** La plupart, non : WinSCP récent (6.5 et plus), OpenSSH récent,
`lftp` et rclone récent marchent sans réglage (mesuré le 21/12, `docs/17_compatibilite_clients.md`). Deux cas
demandent une mise à jour : l'OpenSSH livré avec Windows (9.5, sans échange post-quantique ; installer celui de
Microsoft sur GitHub, ou WinSCP) et les bibliothèques sans post-quantique (libssh2, donc curl ; paramiko). FileZilla
n'est pas mesuré : ne pas le promettre.

**« Et si le serveur est piraté quand même ? »** L'attaquant trouve des fichiers chiffrés pour leurs destinataires et
aucune clé pour les ouvrir. Il peut gêner (bloquer, effacer) : les sauvegardes restent nécessaires. Il ne peut pas lire.

**« Et si le destinataire perd sa clé ? »** Elle est créée sur son poste et ne le quitte jamais ; le kit de
récupération imprimé à la création de son identité est le seul moyen de la refaire. Personne d'autre ne la connaît :
c'est le prix de « seul le destinataire peut lire ».

**« Une seule personne : qui maintient le logiciel ? »** Le code est sous licence AGPL et ouvert : n'importe qui peut le
lire, le reprendre et le maintenir. La politique de traitement des failles est publiée (`SECURITY.md`), avec ses
délais. Il n'y a pas de support payant ni de garantie contractuelle : c'est un logiciel libre, il faut le dire.

**« C'est certifié ? Audité ? »** Non, et nous ne le prétendons pas. Aucun audit externe n'a encore eu lieu : il est
prévu après la publication du code. En attendant, le banc (211 vérifications), le fuzzing et les constats des essais
sont publics.

**« Le post-quantique, ce n'est pas prématuré ? »** Un fichier volé aujourd'hui peut être gardé et déchiffré plus
tard. ML-KEM est normalisé par le NIST (FIPS 203, 2024) et OpenSSH 10 l'utilise par défaut ; Plisur l'impose.

**« Pourquoi pas un service en ligne ? »** Plisur s'installe chez vous ou chez votre infogérant : vos fichiers ne
passent par aucun tiers.

## La vidéo

Cinq scènes, 41 s, toutes tirées de l'illustration du gardien (série « Gardien ») : la constellation des partenaires
s'allume, lien après lien, et des fichiers en partent ; le problème (serveur piraté, fichiers lisibles) ; les fichiers
entrent dans le fermoir-serrure du gardien et en ressortent chiffrés, en or ; la vraie sortie du banc (211
vérifications, 24/12/2026) ; le gardien qui se range à gauche, avec le nom, l'accroche, « Post-quantique · Logiciel
libre (AGPL) · Vérifiable » et la signature. Les titres sont incrustés : elle se comprend sans le
son, comme la regardent la plupart des gens sur LinkedIn.

Ce que la vidéo ne dit pas, volontairement : aucun nom d'éditeur piraté (la diapositive 4 les cite avec leurs
références CVE, dans un cadre où l'orateur peut les expliquer), aucun mot comme « inviolable » ou « certifié », aucun
prix ni « payé une fois ». Elle ne reprend pas le titre « LE GARDIEN » de l'illustration.
