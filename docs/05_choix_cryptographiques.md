# 05 — Choix cryptographiques

Règle d'or : **aucune cryptographie inventée**. On assemble des briques standardisées, auditées et largement
déployées. Toute exception passe par une revue écrite dans ce document.

## 1. Transport : SSH

| Élément | Choix | Remarque |
|---|---|---|
| Échange de clés | `mlkem768x25519-sha256` (défaut d'OpenSSH 10), `sntrup761x25519-sha512` en second, avec son ancien nom `sntrup761x25519-sha512@openssh.com` pour les clients OpenSSH 9.x (dont celui de Windows) | hybrides : il faut casser **les deux** algorithmes ; protège contre l'enregistrement aujourd'hui pour déchiffrement quantique demain |
| Échange de clés, instance de compatibilité | + `curve25519-sha256` | seulement pour le groupe `plisur-compat`, signalé dans les accusés |
| Chiffrement | `aes256-gcm@openssh.com` | chiffrement authentifié ; ChaCha20-Poly1305 retiré le 23/12 (relecture, F8) : Terrapin ne touche pas AES-GCM, même face à un client sans échange « strict » |
| Négociation | échange « strict » (anti-Terrapin), annoncé par le serveur et actif dès que le client le connaît (OpenSSH 9.6+, PuTTY et WinSCP récents) | OpenSSH ne permet pas de l'exiger ; `verifier` contrôle les chiffrements (AES-256-GCM seul) |
| Clé d'hôte | Ed25519, empreinte publiée et épinglée par le client Plisur | signatures post-quantiques (ML-DSA) dès qu'OpenSSH les propose ; pas urgent (doc 01 § 2) |
| Authentification | clés Ed25519, clés matérielles FIDO2 (`sk-ssh-ed25519`) recommandées pour les cabinets | pas de mot de passe ; option « mot de passe généré + code TOTP » réservée aux comptes déposants, à décider (doc 09) |

## 2. Fichiers : age v1 avec destinataires post-quantiques

- Format : spécification C2SP `age-encryption.org/v1`.
- Destinataires : uniquement `age1pq1…` (ML-KEM-768 + X25519 via HPKE), comme age ≥ 1.3 et rage ≥ 0.13. Le serveur
  **refuse** tout fichier en mode B dont un destinataire n'est pas post-quantique (équivalent de
  `AGE_PQC_REQUIRED=YES`).
- Contenu : ChaCha20-Poly1305 par blocs de 64 Kio (STREAM), ce qui permet le chiffrement **au fil de la réception**
  en mode A, sans jamais écrire le clair.
- Bibliothèque : crate `age` du projet rage (version alignée sur rage 0.13 ; à figer au démarrage du code). Pas de fork.
- Plusieurs destinataires par fichier : toutes les clés du compte destinataire (poste principal, poste secondaire,
  clé de récupération), pour ne pas dépendre d'un seul appareil.

## 3. Contenu et manifeste : deux fichiers chiffrés

Chaque dépôt produit deux fichiers age, chiffrés pour les mêmes destinataires :

```
<id>.age            contenu : les octets du fichier, chiffrés au fil de la réception
<id>.manifeste.age  manifeste : nom d'origine, taille, SHA-256 du contenu en clair, date, compte déposant (mode A)
                    ou identité de l'expéditeur (mode B), version ; en mode B, signature du manifeste par l'expéditeur
```

Pourquoi deux fichiers : l'empreinte du contenu n'est connue qu'à la fin du flux, et les clients SFTP renomment
souvent le fichier après coup (WinSCP dépose `bilan.pdf.filepart` puis le renomme en `bilan.pdf`). Le manifeste est
donc écrit à la fermeture et réécrit en cas de renommage ; le contenu n'est jamais réécrit.

- Format du manifeste : binaire à champs de longueur fixe et bornée, ou CBOR strict avec limites ; **pas** de
  désérialisation générique (R-02). Décision au démarrage du code, avec un fuzzing du lecteur dès le premier jour.
- Le nom d'origine n'apparaît jamais sur le disque du serveur ni dans ses journaux (M-10).
- Le client du destinataire vérifie que le SHA-256 du contenu déchiffré correspond au manifeste avant d'écrire le
  fichier.

## 4. Authenticité de l'expéditeur

age n'authentifie pas l'expéditeur : quiconque connaît la clé publique du destinataire peut lui fabriquer un fichier.

| Mode | Preuve d'origine | Force |
|---|---|---|
| B (plisur) | signature Ed25519 du manifeste par la clé de l'expéditeur, vérifiée par le client du destinataire contre la clé de contact vérifiée | forte, ne dépend pas du serveur ; passage à une signature hybride Ed25519 + ML-DSA-65 quand une bibliothèque Rust auditée sera disponible |
| A (dépôt aveugle) | accusé de réception signé par le serveur (compte SSH authentifié, SHA-256 du chiffré, date, type d'échange de clés) | plus faible : atteste ce que le serveur a vu ; dit clairement dans l'interface |

## 5. Gestion des clés des utilisateurs

| Situation | Choix |
|---|---|
| Création | le client génère une identité `age1pq` et une clé de signature Ed25519 sur le poste ; rien n'est généré par le serveur |
| Protection sur Windows | DPAPI lié au compte Windows, TPM quand il existe ; option clé matérielle (YubiKey via les destinataires « tag » d'age ≥ 1.4, à étudier) |
| Récupération | **kit de récupération obligatoire** : une seconde identité `age1pq` imprimée (QR code + texte), ajoutée comme destinataire de tous les fichiers ; test de récupération guidé à l'installation |
| Vérification des contacts | empreinte courte (comme les « numéros de sécurité » de Signal) à comparer de vive voix ; une clé de contact qui change bloque l'envoi jusqu'à nouvelle vérification |
| Annuaire d'organisation | option : le cabinet signe les clés de ses collaborateurs avec une clé d'organisation gardée hors ligne ; le client fait confiance à cette signature |
| Clé de signature du serveur (accusés) | hybride Ed25519 + ML-DSA-65 depuis le 22/12 ; fichier 0400 au facteur, passé par `LoadCredential=` (scellement TPM par `systemd-creds` envisagé) ; `plisur-admin facteur rotation`, que `verifier` réclame au-delà d'un an ; empreinte publiée |

## 6. Aléa, mémoire, temps

- Aléa : générateur du système uniquement (`getrandom`).
- Secrets en mémoire : `zeroize`, et jamais dans les journaux ni les messages d'erreur.
- Comparaisons de secrets : temps constant (`subtle`).
- Horodatage des accusés : horloge système synchronisée (NTS si possible), date incluse dans le journal chaîné.

## 7. Ce qui est exclu

AES-CBC, SHA-1, RSA pour de nouvelles clés, Diffie-Hellman à corps fini, compression avant chiffrement (fuite de
longueur), chiffrement « maison », clés dérivées de mots de passe choisis par l'utilisateur pour protéger des fichiers
(sauf phrase de passe age en dernier recours, générée par l'outil).

## Révision du 22/12/2026 : signatures hybrides

Après l'alerte de décembre 2026 (doc 01) :

| Signature | Avant | Désormais |
|---|---|---|
| Accusés du facteur | Ed25519 | **Ed25519 + ML-DSA-65**, les deux exigées ; format versionné, anciens accusés toujours vérifiables |
| Manifeste du mode B | Ed25519 | **Ed25519 + ML-DSA-65** dès le premier client |
| Identité d'un utilisateur | `age1pq` + Ed25519 | `age1pq` + Ed25519 + ML-DSA-65 |
| Versions publiées | clé de Guillaume | signature hybride, ou SLH-DSA (fondée sur le hachage seul), créée sur son poste |
| Authentification SSH (hôte, utilisateur) | Ed25519 | **inchangée** : OpenSSH n'a pas encore de clés post-quantiques |

Le risque restant, dit tel quel : si Ed25519 tombait, un attaquant capable d'en forger en direct pourrait se faire
passer pour le serveur pendant la connexion SSH. En **mode B**, il ne verrait que du chiffré (`age1pq`), et un dépôt
falsifié serait trahi par la signature hybride du manifeste. En **mode A**, où le serveur chiffre, il lirait le fichier
en clair. Le client Plisur utilise donc le mode B par défaut ; le mode A reste pour les clients SFTP ordinaires.

### Réalisé le 22/12/2026 : accusés hybrides et rotation de la clé

**Bibliothèque : `aws-lc-rs` 1.20** (AWS-LC, dérivée de BoringSSL), pour ML-DSA-65 seulement ; Ed25519 reste chez
`ed25519-dalek`. Raisons : AWS-LC a un module validé FIPS 140-3 et des validations CAVP pour ML-DSA, et son API
ML-DSA est stable. Plisur compile AWS-LC **hors mode FIPS** : même code, mais ce n'est pas une validation pour nous,
et nous ne le prétendons pas. Écartée : RustCrypto `ml-dsa` 0.1, que son propre README dit non auditée, et qui a eu
deux avis de sécurité en 2026. Prix : du C compilé à l'installation (compilateur C nécessaire, `dependances.md`).

**Accusé v2** (`plisur-accuse v2`) : le même texte qu'en v1, avec une séparation de domaine propre
(`plisur-accuse-v2\0`), signé par Ed25519 **et** par ML-DSA-65 (mode pur, contexte vide : le domaine est dans le
message). Les deux signatures sont exigées. Un accusé fait environ 5 Kio (signature ML-DSA de 3 309 octets). La ligne
`cle:` cite l'**identifiant** de la clé : SHA-256 des deux parties publiques, séparé par domaine.

**Anciens accusés** : les accusés v1 (Ed25519 seule) restent vérifiables, mais seulement avec une clé d'avant. Un
accusé v1 qui citerait la moitié Ed25519 d'une clé hybride est refusé : sinon, casser Ed25519 suffirait à en
fabriquer (repli interdit).

**Rotation** (`plisur-admin facteur rotation`) : sous le verrou du journal, que chaque tournée prend aussi (jamais de
tournée pendant une rotation, jamais deux tournées à la fois). L'ancienne partie publique va dans
`/etc/plisur/facteur/anciennes/`, avec le dernier maillon du journal qu'elle a pu signer. La nouvelle clé est écrite à
côté puis mise à la place : l'ancienne partie privée disparaît du système de fichiers (effacement du support non
garanti : chiffrement du disque, doc 17). Un accusé de l'ancienne clé pour un maillon plus récent est tenu pour un
faux. Une tournée qui aurait reçu de systemd l'ancienne clé (copiée au démarrage, avant le verrou) le voit et ne fait
rien. Pas de rotation automatique à la mise à jour : `verifier` avertit pour une clé d'avant le 22/12 ou de plus d'un
an.

### Réalisé le 22/12/2026 : identité et contacts du client (`plisur_client`)

- **Identité** créée sur le poste par `plisur identite creer` : une identité age post-quantique (`age1pq`, pour
  recevoir) et une clé de signature hybride (deux graines de 32 octets), dans `identite.txt`, 0600 sous Unix,
  jamais écrasée. DPAPI sous Windows et kit de récupération : faits depuis (doc 06, EXG-18).
- **Carte de contact** : nom, destinataire `age1pq`, partie publique Ed25519 et ML-DSA-65 ; relue strictement.
- **Empreinte** : SHA-256 séparé par domaine (`plisur-carte-v1`) des trois clés, chacune précédée de sa longueur,
  **sans le nom**. Affichée en 30 chiffres (six blocs de 5 octets réduits à 5 chiffres, comme Signal).
- **Numéro de sécurité** : les deux empreintes en chiffres, rangées dans le même ordre des deux côtés : 60 chiffres
  identiques sur les deux postes. Un contact n'est marqué vérifié que si l'on **saisit** ce numéro (lu par l'autre),
  pas par une simple case à cocher.
- **Changement de clé** pour un même nom : la nouvelle carte remplace l'ancienne, l'envoi est bloqué, l'empreinte de la
  clé vérifiée est gardée, jusqu'à une nouvelle vérification. Une ligne « vérifié » ne vaut que pour la clé
  vérifiée : retoucher le fichier n'y change rien.
- **Signature hybride** commune au facteur et au client : crate `plisur_signature`, seul à dépendre d'AWS-LC.

### Réalisé le 22/12/2026 : réception, accusés et kit de récupération (`plisur_client`)

- **Kit de récupération** (§ 5) : une seconde identité `age1pq`, née avec l'identité. Sa clé publique est sur la carte
  (ligne `recuperation:`) et entre dans l'empreinte : un tiers qui la remplacerait sur une carte changerait le numéro
  de sécurité. Tout envoi est chiffré pour les deux clés. Le secret n'est écrit qu'une fois, dans
  `kit_de_recuperation.txt` (0600 ; depuis le 24/12, protégé par DPAPI sous Windows), à copier ailleurs ou imprimer,
  puis effacer ; il garde aussi l'empreinte de la carte à laquelle il appartient. Sur un poste neuf, l'identité neuve
  rouvre avec `--kit` ce qui était envoyé à l'ancienne ; ses correspondants voient une clé changée et la revérifient.
  Carte et identité changées avant toute publication.
- **Dépôts mode A** ouverts par le client d'après le manifeste que le serveur chiffre pour le destinataire : nom sûr,
  taille et SHA-256 du clair vérifiés. Ils ne sont signés par personne : le client le dit (c'est la limite M-06 du
  mode A). Pour qu'un kit les rouvre aussi, l'administrateur enregistre les deux clés de la carte comme destinataires.
- **Dérogation D9** : la marque `transport: classique` du manifeste du serveur et de l'accusé est montrée. En mode A,
  le clair a traversé un tunnel SSH classique ; en mode B, le fichier restait chiffré post-quantique, seul l'entour
  (comptes, tailles, heures) était exposé : deux messages différents, pour ne pas affoler ni rassurer à tort.
- **Accusés** vérifiés par le déposant avec la clé publique du facteur, donnée par l'administrateur et comparée par
  son identifiant ; la partie « accusés et clé publique » de `plisur_facteur` se compile désormais sur les trois
  systèmes. Le client garde l'empreinte de chaque chiffré déposé (`depots.txt`) pour rapprocher les accusés de ses
  envois. Limite : le client ne connaît pas le dernier maillon des clés retirées (`plisur-admin facteur rotation`) ;
  il fait confiance aux clés que l'administrateur lui a données.

### Réalisé le 22/12/2026 : SSH du client (`plisur_client::ssh`)

- **Pile SSH propre** : `russh` 0.66.2, sur AWS-LC (le même que les signatures), avec seulement les fonctions utiles :
  RSA, DH, ECDSA et SHA-1 ne sont pas compilés. Le client ne dépend ni de l'OpenSSH du système ni, compilé en statique
  (musl), de sa glibc.
- **Échange de clés** `mlkem768x25519-sha256` **seul** (avec l'échange « strict » contre Terrapin) : un serveur qui ne
  le propose pas est refusé avant toute authentification, et le message le dit. Chiffrement ChaCha20-Poly1305 ou
  AES-256-GCM ; clé d'hôte et clé du client en Ed25519.
- **Clé d'hôte épinglée** : `plisur serveur choisir <hôte> <port> <compte> <empreinte SHA256:…>` ; toute autre clé
  arrête la connexion pendant l'échange de clés (« CLÉ D'HÔTE INATTENDUE », avec les deux empreintes). Pas de
  confiance au premier usage : c'est l'administrateur qui donne l'empreinte, par un autre canal.
- **Clé SSH du client** : Ed25519 née sur le poste (`cle_ssh`, format OpenSSH, 0600), distincte de la clé de signature
  hybride ; `plisur identite cle-ssh` affiche la partie publique pour l'administrateur. Elle n'authentifie que le
  compte : ce qui protège les fichiers reste age (`age1pq`) et la signature hybride.
- **Réception** : `plisur recevoir --vers <d>` télécharge `/recus` dans la boîte du poste (noms sûrs seulement, taille
  annoncée tenue, rien écrasé), ouvre ce qui est complet, puis range les fichiers ouverts : rien n'est rouvert ni
  retéléchargé. Les manifestes du serveur (`plisur-manifeste v1`) sont reconnus et sans rôle dans l'ouverture ; la
  marque « transport classique » qu'ils portent sera montrée le 23/12.
- **Prouvé** : banc (dix vérifications : empreinte fausse, serveur sans post-quantique, coupure puis reprise, seconde
  réception sans doublon, clé SSH inconnue…), perte de signal sur une ligne dégradée (`essai_reseau.sh`), client
  statique depuis Debian 11, Ubuntu 20.04, AlmaLinux 8 et Alpine contre le serveur en conteneur.

### Réalisé le 22/12/2026 : envoi en mode B par morceaux, manifeste signé (`plisur_client::envoi`)

- **Format** retenu pour le client : texte ligne à ligne, champs dans un ordre fixe, bornés, relus strictement et
  réécrits pour comparaison (comme les accusés) ; ni CBOR ni désérialisation générique (R-02).
- **Morceaux** de 8 Mio, chacun un fichier age pour le destinataire, dont le clair commence par un en-tête (envoi,
  numéro, total, taille). Une coupure ne renvoie que le morceau en cours ; l'état local garde l'empreinte de chaque
  morceau parti, et la reprise relit le fichier pour vérifier qu'il n'a pas changé.
- **Manifeste** déposé en dernier, chiffré lui aussi : expéditeur et destinataire (empreintes de carte), nom
  d'origine, taille, SHA-256 du fichier et de chaque morceau, signé Ed25519 + ML-DSA-65 (domaine
  `plisur-envoi-v1`). `pour` empêche de transmettre à un tiers un envoi signé pour soi.
- **Ouverture** : rien n'est écrit tant que l'expéditeur (contact vérifié), la signature, le destinataire, chaque
  morceau (envoi, numéro, taille, empreinte) et le fichier entier ne sont pas vérifiés ; assemblage à côté puis
  renommage ; jamais d'écrasement ; noms d'origine limités à des noms sûrs sous Windows, Linux et macOS.

