# 22 — Choix du nom

> Décidé le 23/12/2026. « Coffre » était un nom de travail depuis le 21/12 (Q9). Guillaume, le 23/12 à 8 h 55 : « Ne mets pas la charrue avant les bœufs, tu n'as pas choisi le nom de ton projet. » Puis, à 9 h 04 : un choix se fait sur **5 essais**, pas plus.

**Nom retenu : Plisur.** Guillaume, 23/12, 9 h 15 : « pourquoi ton projet en autonomie ne porterait pas le nom que tu as choisi ? »

## 1. Critères

| # | Critère | Pourquoi |
|---|---|---|
| C1 | Aucune marque antérieure pour des logiciels ou services informatiques (classes de Nice 9 et 42), en France, dans l'Union européenne ou par enregistrement international | pouvoir publier, puis déposer la marque, sans opposition prévisible |
| C2 | Aucun logiciel existant du même nom | éviter la confusion et les conflits de nom de paquet |
| C3 | Nom libre sur GitHub et sur crates.io | dépôt, organisation et paquets Rust au même nom |
| C4 | Un nom de domaine libre (.dev, .org, .fr ou .app) | le site |
| C5 | Ni descriptif ni réglementé | « coffre-fort numérique » est une appellation encadrée (art. L103 du code des postes et des communications électroniques) ; un mot courant ne se protège pas |
| C6 | Dit quelque chose du produit, se prononce en français comme en anglais | se retenir, s'expliquer en une phrase |

## 2. Les cinq finalistes

| Nom | C1 marques | C2 logiciels | C3 GitHub, crates.io | C4 domaines | C5, C6 | Verdict |
|---|---|---|---|---|---|---|
| Coffre | 48 marques contenant « coffre » en classes 9 ou 42 (base mondiale de l'OMPI), dont COFFRE FORT (Micro Application) et Oxileo Coffre | Coffreo, et beaucoup d'autres | — | — | mot courant, voisin de l'appellation réglementée | ❌ |
| Taiseux | aucune marque trouvée (OMPI, toutes classes) | **un logiciel de bureau porte déjà ce nom** : `gill3s/taiseux` (calcul des plus-values crypto, hors ligne) | dépôt pris | .dev et .fr sans serveurs de noms | évocateur (« qui se tait ») | ❌ (C2) |
| Scellis | non vérifié | — | **compte GitHub « Scellis » pris** | .com, .fr et .app pris | évocateur (sceller) | ❌ (C3, C4) |
| Gardelune | aucune marque contenant « gardelune » (OMPI) | aucun trouvé | aucun dépôt, nom libre ; aucun crate | .fr sans serveurs de noms ; .com et .app pris | ne dit rien du produit | ⚠️ (C6) |
| **Plisur** | **une seule marque** : PLISUR, FR 5170733, déposée le 06/08/2025, enregistrée le 19/12/2025, titulaire Franck Ditutala (Paris), **classes 2, 6, 17 et 37** (métaux en feuilles, constructions métalliques, isolation, couverture de toits). Rien en 9 ni en 42 ; aucune marque européenne ni internationale (data.inpi.fr couvre les trois bases, à jour du 18/12/2026). Aucune marque « pli sur » | aucun trouvé (recherche web, GitHub) | aucun dépôt, nom libre ; `cargo search plisur` : aucun crate | .dev, .org et .app sans serveurs de noms ; **.fr et .com pris** le 05/08/2025 chez IONOS (le .fr au nom de la société COUVR'UP), sans site en ligne | « pli sûr » : le pli confidentiel, le courrier remis en main propre ; cohérent avec le facteur et les accusés de réception du produit | ✅ |

Avant la règle des cinq, d'autres noms avaient été écartés : Vauban (bastion de sécurité libre en Rust déjà existant), Barbacane (passerelle d'API en Rust, barbacane.dev), Huis clos (marque française HUIS CLOS n° 4950528, classes 9 et 42), Ostium (marque d'une plateforme d'échange de cryptomonnaies, compte GitHub pris), Plico (plusieurs logiciels, dont un crate Rust), Scrinium (projet .NET, compte GitHub pris), Obsigna (logiciel de chiffrement sous Linux, compte GitHub pris), Sigillo (gestionnaire de secrets libre, 131 étoiles), Kofr (outil en ligne de commande pour Kafka).

## 3. Pourquoi Plisur malgré la marque PLISUR

- En droit des marques, une marque ne protège que les produits et services pour lesquels elle est enregistrée (principe de spécialité), sauf renommée. Des tôles et de la couverture de toits ne sont ni identiques ni similaires à un logiciel de transfert de fichiers ou à un service d'hébergement. La marque PLISUR n'est pas renommée.
- Ce que l'on perd : les domaines plisur.fr et plisur.com. Le site ira sur plisur.dev (ou plisur.org), à acheter.
- Ce qui reste à faire avant la publication : aucune autre recherche n'est nécessaire pour publier sous ce nom. Le dépôt de la marque est un choix de Guillaume (voir § 5).

Limites de l'étude : la recherche phonétique de l'OMPI renvoyait « internal error » le 23/12 ; les recherches ont été faites sur data.inpi.fr (bases française, européenne et internationale) et par mot exact ou contenu. Une absence de serveurs de noms ne prouve pas qu'un domaine soit libre : la disponibilité se confirme au moment de l'achat. Ce document n'est pas un avis juridique.

## 4. Ce que le nom change

| Avant | Après |
|---|---|
| Coffre | Plisur |
| crates `coffre_*` (dix) | `plisur_*` |
| programmes `coffre` (client), `coffre-admin`, `coffre-sftp`, `coffre-facteur`, `coffre-agent`, `coffre-mcp`, `coffre-interface` | `plisur`, `plisur-admin`, `plisur-sftp`, `plisur-facteur`, `plisur-agent`, `plisur-mcp`, `plisur-interface` |
| `/etc/coffre`, `/var/lib/coffre`, `/srv/coffre` | `/etc/plisur`, `/var/lib/plisur`, `/srv/plisur` |
| site, présentation, kit de lancement, vidéos, logos | au nouveau nom |

Le renommage se fait d'un bloc, avant la publication, suivi de toutes les vérifications (banc, tests Linux et Windows, conteneur, paquets, clients réels). « Coffre-fort numérique », quand il désigne l'appellation légale, reste écrit tel quel. Aucun serveur n'est encore déployé : rien à migrer.
