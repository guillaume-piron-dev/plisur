# Relecture outillée de ce qui sera public (23/12/2026)

Faite le 23/12, de 4 h 20 à 5 h, ligne de la feuille de route du 27/12, 6 h 43 (Guillaume, 22/12 : « pas une
coquille »). Trois outils, tous en local ; les deux scripts restent dans le dépôt pour les prochaines relectures.

| Outil | Sur quoi | Comment le relancer |
|---|---|---|
| LanguageTool 6.6, serveur local (`languagetool.org`, SHA-256 de l'archive `53600506…11631`) | les 55 fichiers `.md` suivis, les 9 pages du site, les textes de la présentation (`deck.js`) et les cartons de la vidéo (`montage.py`) : 3 664 paragraphes et cellules de tableau au dernier passage, français et anglais reconnus paragraphe par paragraphe | `java -cp languagetool-server.jar org.languagetool.server.HTTPServer --port 8081`, puis `python revues/outils/relecture.py --sortie <rapport.md>` |
| lychee (image Docker `lycheeverse/lychee`) | tous les liens des mêmes fichiers : d'abord hors ligne (fichiers et ancres), puis en ligne | voir plus bas |
| `revues/outils/chiffres.py` | chaque chiffre annoncé comparé à sa mesure : ce que le banc attend (`xtask`), les vérifications de chaque essai, les clients du doc 17, les tests d'un fichier, les tests du dépôt (journal d'une chaîne de vérification) | `python revues/outils/chiffres.py --journal <journal>` ; code de sortie 1 au moindre écart |

lychee, depuis la racine du dépôt (les pages du site ont des liens absolus, d'où `--root-dir`) :

```sh
docker run --rm -v "$PWD":/input:ro -w /input lycheeverse/lychee --offline --include-fragments $(git ls-files '*.md')
docker run --rm -v "$PWD":/input:ro -w /input lycheeverse/lychee --root-dir /input/site/pages \
  --exclude 'github\.com/guillaume-piron-dev/plisur' --exclude localhost --max-concurrency 4 \
  $(git ls-files '*.md' 'site/pages/*.html')
```

Les diapositives ont été rendues en images et regardées toutes les treize ; vingt images de la vidéo (une toutes les deux
secondes) aussi.

## Ce qui était faux, et corrigé

**Chiffres périmés** (trouvés par `chiffres.py`, 11 écarts au premier passage, 0 au dernier ; 46 annonces suivies) :

| Où | Annoncé | Mesuré |
|---|---|---|
| README, tableau des briques | `coffre-admin` 30 vérifications, `coffre-facteur` 23, paquets 42, systemd 7, vraie machine 11 | 35, 40, 48, 9, 14 |
| README, commande de test | « les 245 tests » | 266 ; remplacé par « tous les tests », qui ne vieillit pas |
| `paquet/lisez_moi.md` | 14 vérifications par système, 42 en tout | 16 et 48 |
| doc 18 (parcours) | 136 tests, banc 98, conteneur 12, paquets 42, 42/42 et 11/11, 7/7 sous systemd, « 30 contrôles » | 266, 186, 20, 48, 48/48 et 14/14, 9/9, « plus de 30 contrôles » (37 ou 38 selon la machine) |
| doc 19 (paquets) | 14 vérifications par système | 16 (le passage du 22/12 au soir) |
| guide de l'administrateur | paquets 42/42, vraie machine 11/11 | 48/48, 14/14 ; écrits par moi le 23/12 à 3 h à partir du doc 18 périmé |
| `docs/maintenance_et_reprise.md` | « 90 tests au 21/12 » | « tous les tests » |
| présentation, « Où en est Coffre » | 176 vérifications ; guides « en cours » | 186 ; guides faits |
| présentation, « Ne nous croyez pas » | « 176 vérifications rejouées à chaque modification » | 186 aujourd'hui ; la capture garde son 176, datée du 23/12 sur GitHub, et la note de l'orateur dit les deux |

Les nombres eux-mêmes ont été vérifiés dans les journaux avant d'écrire : paquets 48/48 (chaînes 22 et 23 du 22/12),
vraie machine Debian 13 14/14 (`coffre-p13b`), 9 vérifications sous systemd dans ce même passage, 266 tests sous Linux et
151 sous Windows (chaîne 49 du 23/12), banc 186/186 (chaîne 49).

**Langue** (trouvé par LanguageTool, puis lu à la main) :

- `README.en.md` : « encrypted on arrival to the recipient's key » → « encrypted, as it arrives, to the recipient's key ».
- `SECURITY.md`, doc 20 : « cyber-résilience » → « cyberrésilience », le titre officiel français du règlement (UE)
  2024/2847, « règlement sur la cyberrésilience ».
- doc 16 : « phase 2 et 3 » → « phases 2 et 3 » ; doc 17 : « ouverte compte par compte par l'administrateur » → « ouverte
  par l'administrateur, compte par compte » ; doc 10 : codes de sortie écrits en phrase ; guide du partenaire : virgule
  manquante ; `decisions.md` : « qu'hors conteneur » → « qu'en dehors du conteneur » ; feuille de route : « regénérer »
  → « régénérer » ; `communication/lisez_moi.md` : « git » → « Git » ; `montage.py` : commentaire « de debut à fin ».
- Présentation : « en age post-quantique » (lu comme « âge ») → « au format age post-quantique » ; « ML-DSA-65 » coupé
  en fin de ligne sur la diapositive 8 → phrase retournée pour qu'il tienne ; note de l'orateur « ne rien dire pendant »
  complétée.
- doc 08 : deux codes avec une barre `|` dans un tableau (`compte creer|lister`) coupaient la cellule sur GitHub ;
  barres échappées. `relecture.py` vérifie désormais ce cas dans tous les tableaux.

**Liens** : aucun lien interne cassé (190 liens et ancres). En ligne, 163 réussis ; les 3 refus extérieurs sont des
protections contre les robots, les pages existent (Akamai : 403 au robot, lue autrement ; liste de PuTTY : connexion
refusée au robot, lue autrement ; EUR-Lex, règlement d'exécution 2025/2392 : délai dépassé, page trouvée par recherche).

## Ce qui reste, et pourquoi ce n'est pas une faute

- Les pages du site contiennent `{depot}` et d'autres champs remplis par `site/construire.py` ; lychee les voit bruts.
  Les liens vers le dépôt ne répondront qu'une fois le dépôt public (choix de Guillaume, #26). Les mentions légales
  attendent ses décisions.
- 439 remarques de LanguageTool laissées après lecture (452 avant les corrections) : noms propres et termes techniques (liste dans
  `revues/outils/mots_du_projet.txt`), paragraphes bilingues pris pour de l'anglais, choix d'écriture (« quoi faire »,
  « mais » sans virgule, chiffres en chiffres), cellules de tableau sans verbe, et les champs du site encore vides.

## Pour la prochaine relecture

`chiffres.py` liste aussi tout « N tests », « N vérifications » ou « N/N » de l'état présent qu'il ne connaît pas : un
nouveau chiffre ne peut pas échapper à la comparaison. Les journaux datés (feuille de route, constats, revues,
décisions) gardent leurs chiffres d'époque et ne sont pas comparés.
