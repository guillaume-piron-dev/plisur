# Fuzzing : résultats des séances longues

Toutes les séances tournent en local, sur le poste de développement (libFuzzer, AddressSanitizer, chaîne nightly,
`nice 19`, trois processus au plus) ; sur GitHub, le workflow « Fuzzing » ne se lance qu'à la main (décision du 24/12).
Chiffres relevés dans les journaux de libFuzzer (`fuzz/artifacts/<séance>/`, hors dépôt) : nombre d'exécutions,
couverture (`cov`, arêtes atteintes) et taille du corpus en fin de séance. **Aucune séance n'a trouvé de plantage, de
dépassement de mémoire ni de dépassement de temps.**

| Séance (début, fin) | Cible | Exécutions | Couverture | Corpus |
|---|---|---|---|---|
| 21/12 13 h 27 - 22/12 5 h 29 | `paquet` (lecteur de trames SFTP) | 7 384 772 350 | 1 293 | 2 535 |
| 21/12 13 h 27 - 22/12 5 h 29 | `session` (session SFTP complète) | 1 839 361 949 | 1 724 | 2 407 |
| 22/12 17 h 53 - 18 h 50 | `paquet` | 703 333 184 | 1 293 | 2 190 |
| 22/12 17 h 53 - 18 h 50 | `session` | 171 961 266 | 1 781 | 2 080 |
| 22/12 17 h 53 - 18 h 50 | `lecteurs` (lecteurs du client) | 433 682 643 | 3 342 | 1 532 |
| 22/12 19 h 15 - 23/12 0 h 33 (interrompue, voir plus bas) | `paquet` | 571 249 355 | 1 293 | 2 197 |
| 22/12 19 h 15 - 23/12 0 h 33 | `session` | 135 512 119 | 1 781 | 2 081 |
| 22/12 19 h 15 - 23/12 0 h 33 | `lecteurs` | 336 297 447 | 3 355 | 1 447 |
| 23/12 2 h 18 - 5 h 39 (reprise) | `paquet` | 549 299 942 | 1 293 | 2 197 |
| 23/12 2 h 18 - 5 h 39 | `session` | 130 885 067 | 1 781 | 2 092 |
| 23/12 2 h 18 - 5 h 39 | `lecteurs` | 325 035 683 | 3 370 | 1 440 |
| 23/12 6 h 22 - 9 h 24 | `agent_ia` (session MCP, réponse de l'IA locale, accusés) | 110 646 374 | 3 842 | 3 092 |
| 23/12 11 h 47 - 11 h 58 (premier essai, 10 min) | `admin` (fichiers lus par `plisur-admin`) | 18 403 935 | 1 787 | 2 404 |
| 23/12 15 h 28 - 15 h 39 (premier essai, 10 min) | `audit` (version, paquet et `KEXINIT` d'un serveur quelconque) | 42 543 094 | 476 | 419 |
| 23/12 15 h 28 - 15 h 39 (10 min, avec le lecteur des reçus ouverts) | `lecteurs` | 22 119 794 | 3 476 | 1 503 |
| 23/12 17 h 10 - 19 h 12 (2 h) | `paquet` | 365 210 248 | 1 293 | 2 196 |
| 23/12 17 h 10 - 19 h 12 | `session` | 87 802 630 | 1 783 | 2 068 |
| 23/12 17 h 10 - 19 h 12 | `agent_ia` | 29 113 750 | 3 912 | 2 441 |
| 24/12 0 h 30 - 3 h 28 (moteur série de curve25519-dalek) | `paquet` | 538 125 282 | 1 293 | 2 197 |
| 24/12 0 h 30 - 3 h 28 | `session` | 129 282 022 | 1 784 | 2 084 |
| 24/12 0 h 30 - 3 h 28 | `agent_ia` | 41 366 282 | 3 960 | 2 505 |
| 24/12 3 h 30 - 6 h 27 | `lecteurs` | 254 786 875 | 3 615 | 1 566 |
| 24/12 3 h 30 - 6 h 27 | `admin` | 104 356 207 | 1 873 | 2 702 |
| 24/12 3 h 30 - 6 h 27 | `audit` | 611 429 385 | 476 | 412 |
| 24/12 22 h 04 - 25/12 0 h 06 (2 h, code de la 0.9.0-rc1) | `enveloppe_age` (premier essai long) | 4 779 974 | 3 728 | 621 |
| 24/12 22 h 04 - 25/12 0 h 06 | `session` | 80 988 042 | 1 791 | 2 086 |
| 24/12 22 h 04 - 25/12 0 h 06 | `paquet` | 341 880 990 | 1 293 | 2 196 |
| 25/12 0 h 06 - 1 h 37 (1 h 30, code de la 0.9.0-rc1) | `lecteurs` | 55 402 971 | 3 806 | 2 090 |
| 25/12 0 h 06 - 1 h 37 | `admin` | 43 802 627 | 1 874 | 2 660 |
| 25/12 0 h 06 - 1 h 37 | `audit` | 279 863 548 | 476 | 398 |
| 25/12 0 h 06 - 1 h 37 | `agent_ia` | 17 911 488 | 3 982 | 2 502 |

La séance du 22/12 au soir s'est arrêtée à 0 h 33 : le processus qui la portait a été fermé avec l'application qui
l'avait lancée. Elle a repris à 2 h 18 sur le même corpus ; depuis, chaque contrôle d'une séance compte aussi les
processus, pas seulement les plantages.

Corpus minimisés à la fin de la nuit du 24/12 (`cargo fuzz cmin`), puis copiés hors du dépôt (47 Mo) : `paquet`
2 542 → 2 200 entrées, `session` 2 878 → 2 085, `agent_ia` 3 817 → 2 487, `lecteurs` 3 429 → 1 551, `admin`
3 222 → 2 660, `audit` 522 → 401. Les six cibles ont tourné près de trois heures chacune cette nuit-là, sans plantage.

Depuis la nuit du 24/12, le fuzzing est construit sur le moteur série de curve25519-dalek, celui des programmes livrés
(vérifié dans les empreintes de Cargo : `revues/2026_12_23_curve25519_dalek.md`).

Les séances du 21 et du 22/12 ont tourné sur le code d'alors, avant le renommage en Plisur (23/12) ; le renommage n'a
pas touché aux lecteurs.

## Ce que chaque cible essaie

- `paquet` : chaque trame SFTP v3 lue par `plisur_protocole`, bornée ; une trame acceptée doit se réécrire à l'identique.
- `session` : une session SFTP entière jouée contre la vue virtuelle et les règles de dépôt (`plisur_sftp`).
- `lecteurs` : manifestes, manifestes du serveur, cartes de contact, kits, état d'envoi, serveur choisi, historique des
  reçus (et, sur le même texte depuis le 23/12, `recus_ouverts.txt` de l'écran Reçus), fichier de secret, noms de
  fichier, en-tête de morceau (le premier octet choisit le lecteur).
- `audit` (depuis le 23/12) : ce que `plisur serveur audit` et la sonde lisent d'un serveur quelconque avant tout
  échange de clés, donc sans authentification : ligne de version, paquet SSH non chiffré, `KEXINIT`. Graines :
  `sh fuzz/graines_audit.sh`.
- `agent_ia` : messages MCP, réponses de l'IA locale, accusés et clé des accusés vus du client.
- `enveloppe_age` (#2, depuis le 24/12) : l'enveloppe `age` d'un fichier reçu, telle que le client l'ouvre : entrée
  quelconque, clair vraiment chiffré pour une identité d'essai créée au lancement (rouvert à l'identique), vraie
  enveloppe altérée (jamais ouverte jusqu'au bout), en-tête au-delà des bornes (refusé avant d'appeler age). La lecture
  de l'en-tête reste bornée, le clair n'est jamais plus long que l'entrée, et une entrée de plus de 10 secondes est une
  faute (`-timeout=10`, posé par `fuzz_long.sh`). Graines : `sh fuzz/graines_enveloppe_age.sh`.
- `admin` (depuis le 23/12) : ce que `plisur-admin` lit de fichiers écrits à la main ou exportés d'ailleurs : export
  d'un annuaire, `derogation.txt`, `revoques.txt`, configuration d'OpenSSH relue, destinataires d'un compte ; et
  l'anonymisation du diagnostic, qui ne doit laisser passer aucun nom de compte. Graines : `sh fuzz/graines_admin.sh`.

Chaque cible vérifie, en plus de « ne panique pas », qu'une entrée acceptée n'a qu'une écriture (décision du 22/12).

## Rejouer

`sh fuzz/graines_lecteurs.sh`, `sh fuzz/graines_agent_ia.sh`, `sh fuzz/graines_admin.sh`, `sh fuzz/graines_audit.sh` et
`sh fuzz/graines_enveloppe_age.sh` préparent les graines, puis `sh fuzz/fuzz_long.sh`
(chaîne nightly, voir CONTRIBUTING). Les corpus restent sur le poste (`fuzz/corpus/`, hors dépôt).

## Reste à faire

- Minimiser les corpus (`cargo fuzz cmin`) et en garder une copie hors du dépôt.
