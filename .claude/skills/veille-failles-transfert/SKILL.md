---
name: veille-failles-transfert
description: Analyser une nouvelle faille publique (CVE, avis de sécurité) touchant un logiciel de transfert de fichiers, OpenSSH, SFTP, age/rage, russh ou une dépendance du projet Plisur, et en tirer les conséquences. Utiliser quand une faille de ce domaine est publiée ou signalée, ou lors de la veille mensuelle.
---

# Veille sur les failles du domaine

## Étapes

1. **Collecter** : identifiant, produit, versions, date, exploitation active ou non (catalogue KEV de la CISA),
   cause racine technique, source primaire (avis de l'éditeur, NVD, analyse d'un chercheur). Pas de conclusion sur la
   seule foi d'un article de presse.
2. **Sommes-nous touchés directement ?**
   - OpenSSH : comparer avec la version installée sur le banc et chez les clients (`sshd -V`) ; si oui, c'est une
     urgence : procédure de signalement CRA si le produit est concerné, consigne de mise à jour.
   - age / rage / russh / autre dépendance : `cargo audit`, `cargo deny check advisories`, puis lecture de l'avis.
3. **Sommes-nous touchés par la même cause ?** Même si le produit n'est pas le nôtre (CrushFTP, SFTPGo…), chercher le
   même motif dans notre code : `rg` sur les fonctions concernées, relecture des lecteurs et de la vue virtuelle.
   Écrire un test qui rejoue le motif de l'attaque contre notre code.
4. **Mettre à jour** `docs/02_failles_des_logiciels_de_transfert.md` (ligne du tableau + règle tirée si elle est
   nouvelle) et, si besoin, le modèle de menaces et les exigences.
5. **Ajouter le motif au banc d'attaque** (phase 4 du plan) pour qu'il soit rejoué à chaque version.
6. **Signalement CRA** : si une vulnérabilité **exploitée** touche une version publiée de Plisur, suivre la procédure
   de la skill `publication` (alerte précoce dans les 24 h).
