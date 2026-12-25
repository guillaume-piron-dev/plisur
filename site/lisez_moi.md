# Le site public de Plisur

Site statique, sans cookie, sans traceur, sans script et sans rien d'un autre site (pas même une police) : la politique
de sécurité du contenu de chaque page n'autorise que le site lui-même. Ni tarifs, ni devis, ni factures : Plisur est
libre et ne se vend pas (décision du 22/12).

| Page | Fichier |
|---|---|
| Accueil | `pages/index.html` |
| NIS 2 | `pages/nis2.html` |
| Post-quantique | `pages/post_quantique.html` |
| Migration FTP | `pages/migration_ftp.html` |
| Sécurité, signalement des failles | `pages/securite.html` |
| Télécharger et vérifier | `pages/telecharger.html` |
| Alternatives (MOVEit, SFTPGo, OpenSSH) | `pages/alternatives.html` |
| Aide | `pages/aide.html` |
| Mentions légales et confidentialité | `pages/mentions_legales.html` |
| Page introuvable | `pages/404.html` |
| En anglais : accueil, sécurité, téléchargement | `pages/en/index.html`, `security.html`, `download.html`, gabarit `gabarit_en.html` |

Une page anglaise nomme sa page française dans `ANGLAIS` (`construire.py`), qui relie les deux (`hreflang`) ; un fait
changé dans l'une se change dans l'autre. L'essentiel seulement est traduit : les guides et le client restent en français.

Le tableau des clients SFTP mesurés (doc 17) est écrit une fois, dans `pages/_clients.inc`, et repris par deux pages.

## Construire et regarder

```sh
python3 site/construire.py                # aperçu : valeurs d'attente bien visibles, dans site/public/
python3 -m http.server -d site/public 8000
```

`construire.py` refuse une page qui ne suit pas les règles du site : titre de 60 caractères au plus, description de
155 au plus, un seul `h1`, aucun style ni script en ligne, aucune ressource d'un autre site, aucun lien interne cassé,
aucune variable non remplacée. Il écrit aussi `robots.txt`, `.nojekyll`, `.well-known/security.txt` (RFC 9116) et,
avec un domaine, `CNAME` et `sitemap.xml`. Données structurées : `SoftwareApplication` (accueil) et `FAQPage` (aide).

Essayé le 23/12 dans Chrome, en clair et en sombre, sur ordinateur (1280 px) et téléphone (390 px) : aucune erreur,
aucune requête refusée, aucun débordement horizontal.

**Accessibilité (RGAA 4.1)** : `python3 -I site/verifier_accessibilite.py` après `construire.py`, sans réseau ni
dépendance. Il vérifie les pages construites (langue, titres uniques, identifiants, niveaux de titres, alternatives
des images, nom des liens et liens vagues, étiquettes des champs, lien d'évitement, régions, en-têtes de tableaux,
zoom) et le contraste de chaque couple texte et fond de `style.css`, en clair et en sombre. Le 23/12 : 9 pages, 27
couples × 2 thèmes, **0 écart** ; le contraste le plus faible est 5,01:1 (surtitre, en clair ; minimum 4,5:1).
Essayé aussi sur une page faite de fautes : chacune trouvée. Restent à voir à la main : sens des alternatives, ordre
de lecture, focus visible au clavier, agrandissement à 200 %.

Le 25/12, 13 pages passées en plus par axe-core 4 dans Chromium (WCAG 2.2 AA et bonnes pratiques), en clair et en sombre, à
1 280 et 320 pixels de large (320 équivaut à un agrandissement de 400 %), avec le texte espacé du critère 10.12, puis au
clavier : chaque arrêt de Tab visible et marqué, le lien d'évitement en premier. Trouvé et corrigé : tableaux défilants
qu'on ne pouvait pas faire défiler au clavier, en-têtes de colonne vides, une section au nom absent, un débordement avec le
texte espacé. **0 écart** ensuite ; le script vérifie désormais les trois premiers. Reste à faire par une personne : le
sens des alternatives et l'ordre de lecture avec un lecteur d'écran.

## Mettre en ligne sur GitHub Pages

Une fois le dépôt public (le workflow est sauté avant) :

1. Le workflow est `.github/workflows/pages.yml` ; il ne se lance pas tant que `PLISUR_DOMAINE` n'est pas donné. Il
   donne lui-même `PLISUR_DEPOT`, le nom du dépôt (sur un poste : `PLISUR_DEPOT=propriétaire/dépôt python3
   site/construire.py`).
2. Settings → Pages → Source : **GitHub Actions**.
3. Settings → Secrets and variables → Actions → **Variables** : `PLISUR_DOMAINE` (le domaine, sans `https://`),
   `PLISUR_EDITEUR` et `PLISUR_CONTACT` (mentions légales : **à décider par Guillaume**, c'est son nom qui y paraît).
   Sans elles, le workflow refuse de publier : aucune valeur d'attente ne part en ligne. Facultatives :
   `PLISUR_CHEMIN` (sans domaine propre : domaine `compte.github.io`, chemin `/plisur`), `PLISUR_EMPREINTE` (empreinte
   de la clé des versions, affichée par `publication/creer_cle.sh`, à donner avant la première version) et
   `PLISUR_GOOGLE` (jeton de Google Search Console).
   Sous un chemin, le `robots.txt` lu par les moteurs est celui de la racine du domaine : il doit autoriser le chemin.
4. Avec un domaine propre, chez le registraire du domaine : les enregistrements que GitHub indique pour Pages (A et AAAA pour le domaine nu,
   ou CNAME pour un sous-domaine), puis Settings → Pages → Custom domain, et **Enforce HTTPS**.
5. Contrôler : `sh site/verifier_tls.sh <domaine>`.

Le workflow reconstruit le site à chaque modification de `site/` ou `marque/`, à chaque version publiée (il y pose le
dépôt apt signé de la dernière version, après avoir vérifié sa signature) et chaque mois (security.txt doit expirer
moins d'un an après sa date).

## HTTPS : ce qui est assuré, et par qui

- **HTTPS seul** : Chrome avertit avant d'ouvrir un site public en HTTP. Avec Enforce HTTPS, GitHub renvoie toute
  adresse `http://` vers `https://` ; `verifier_tls.sh` le contrôle.
- **Certificat et renouvellement** : GitHub Pages obtient et renouvelle le certificat lui-même (Let's Encrypt). Les
  durées maximales baissent (200 jours depuis le 15/03/2026, 100 jours à partir du 15/03/2027) : les certificats de
  Let's Encrypt sont déjà plus courts, et `verifier_tls.sh` contrôle la durée et la date d'expiration.
- **Aucune autorité ECDSA P-256** : à partir du 15/03/2027, Chrome refusera tout certificat dont la chaîne passe par une
  autorité à clé ECDSA P-256 (annonce du 03/12/2026). Les chaînes ECDSA de Let's Encrypt utilisent des clés P-384 ;
  `verifier_tls.sh` contrôle chaque certificat d'autorité réellement envoyé, et nomme la racine à vérifier une fois.
- **HSTS** : GitHub Pages ne permet pas d'ajouter d'en-tête HTTP à un site. Deux voies : un domaine en `.dev`, `.app` ou
  `.page`, que tous les navigateurs traitent en HSTS d'office (domaines de premier niveau préchargés), ou un autre
  hébergeur qui envoie l'en-tête (un hébergeur en France, par exemple ; les mentions légales seraient alors à
  changer). `verifier_tls.sh` dit ce qu'il en est.

`verifier_tls.sh` essayé le 23/12 sur deux sites existants : `guillaume-piron-dev.github.io` (GitHub Pages : chaîne
Let's Encrypt RSA, HSTS envoyé pour `github.io`, certificat de 89 jours ; seul manque security.txt, que ce site n'a
pas) et `letsencrypt.org` (chaîne ECDSA P-384 jusqu'à ISRG Root X2, feuille P-256 à juste titre non signalée : la règle
de Chrome vise les autorités ; 0 échec).
