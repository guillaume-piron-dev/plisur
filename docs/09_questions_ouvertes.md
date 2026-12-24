# 09 — Décisions et questions ouvertes

Le 21/12/2026, Guillaume a confié le projet en autonomie (« C'est ton projet en autonomie, vas-y ; ce sont tes
recherches, on va faire ça »). Les recommandations ci-dessous deviennent donc des décisions, **sauf** celles qui
engagent de l'argent, une marque ou un client : elles restent à Guillaume.

## Décidé le 21/12/2026

| N° | Sujet | Décision | Pourquoi |
|---|---|---|---|
| Q1 | Architecture | décisions D1 à D7 du doc 04 adoptées | réponse directe aux failles du doc 02 |
| Q2 | Licence | **AGPL-3.0-or-later** pour le serveur, le facteur, l'administration et les clients ; la bibliothèque qui lirait le format d'enveloppe serait sous **Apache-2.0** (elle n'existe pas encore à part : tout le code est sous AGPL) ; contributions sous le **DCO** (`Signed-off-by`, Q11), sans accord de cession : le projet n'a pas de licence commerciale | un client de chiffrement fermé revient à « faites-moi confiance » ; l'AGPL oblige un concurrent qui en ferait un service à publier ses modifications ; une bibliothèque de format permissive rassure sur la pérennité des fichiers |
| Q2 bis | Interface Slint | Slint sous **GPLv3**, compatible avec l'AGPL-3.0 ; mention « fait avec Slint » affichée quand même dans « À propos » | une attribution s'oublie vite : elle est affichée dès le début |
| Q3 | Mots de passe pour les déposants | **non en v1** ; invitation à usage unique via le client de réception, qui crée la clé | pas de PAM ni de surface supplémentaire |
| Q4 | Accès sans post-quantique | **désactivé par défaut**, ouvert compte par compte, port séparé, dépôts marqués « transport classique » (D9, doc 11) ; **réalisé le 22/12** (doc 04 § 4) | le banc a montré le 21/12 que l'OpenSSH livré avec Windows 11 n'a aucun échange post-quantique ; lot 1.8 mesuré le 21/12 (doc 17) : WinSCP 6.7.2, OpenSSH 10.4 de Microsoft, `lftp`, rclone 1.76 passent ; FileZilla non mesuré ; libssh2 (curl), paramiko, asyncssh sans liboqs et rclone 1.60 refusés |
| Q7 | Portail web | pas avant un audit externe de la v1 | surface qui a fait tomber MOVEit, CrushFTP, ShareFile |
| Q8 | Hébergement du code | dépôt **privé** de travail pendant le prototype ; publication sur **guillaume-piron-dev** quand : le prototype marche de bout en bout, les exigences annoncées sont vérifiées, `SECURITY.md` et le DCO sont en place, gitleaks passe sur tout l'historique | guillaume-piron-dev reste impeccable ; les commits sont déjà signés avec l'identité guillaume-piron-dev, l'historique pourra être publié tel quel |

## À Guillaume : tranché, ou encore ouvert

| N° | Sujet | Ma recommandation |
|---|---|---|
| Q9 | Nom | ✅ tranché le 23/12/2026 : **Plisur** (confirmé par Guillaume à 9 h 15) ; étude (`docs/22_choix_du_nom.md`) |
| Q10 | Budget d'audit externe | **ouvert** : aucun budget ni demande de subvention en cours (NLnet écarté le 24/12 : ses règles excluent un travail fait avec une IA). Pas de version 1.0 sans audit |
| Q11 | Texte du CLA | **Réglé le 22/12** : plus de vente, donc plus de CLA ; chaque commit porte un `Signed-off-by` (Developer Certificate of Origin) |
| Q13 | Signature du client Windows | Microsoft Store (gratuit, sans avertissement), SignPath Foundation (gratuit pour le logiciel libre sans double licence, éditeur affiché SignPath Foundation), certificat OV (payant). **Tranché par Guillaume le 22/12 à 20 h 25 : SignPath**, demande déposée après la première version publique ; pas de Store pour l'instant |
