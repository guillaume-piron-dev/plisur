---
name: publication
description: Préparer une version publiable du projet Plisur (transfert de fichiers sécurisé) — contrôles, SBOM, signatures, notes de version — ou traiter un signalement de vulnérabilité au titre du Cyber Resilience Act. Utiliser quand Guillaume parle de version, release, publication ou de faille signalée.
---

# Publication d'une version, et signalement des vulnérabilités

Toute action vers l'extérieur (tag poussé, publication, envoi à l'ENISA ou au CERT-FR, message à un rapporteur) demande l'accord
explicite de Guillaume. Cette skill prépare tout et s'arrête avant.

## A. Préparer une version

1. Toutes les exigences `EXG-xx` de la version sont vérifiées (skill `revue-securite`, rapport daté).
2. Version et journal des changements à jour ; aucune fonction décrite qui ne soit pas entièrement testée.
3. Construction reproductible : deux constructions propres donnent les mêmes empreintes SHA-256.
4. SBOM SPDX (syft, comme le workflow « Sécurité » : décision du 22/12), joint à la version.
5. Signature des binaires et du SBOM (clé de signature de version de Guillaume, jamais copiée dans le dépôt).
6. Notes de version : nouveautés, corrections de sécurité (identifiants), versions d'OpenSSH requises, durée de support.
7. Préparer le tag et la publication **sans les pousser** ; présenter à Guillaume la liste exacte de ce qui partira.

## B. Vulnérabilité signalée ou découverte

1. Accuser réception au rapporteur (texte préparé, envoi par Guillaume).
2. Reproduire, évaluer la gravité (CVSS 4.0), identifier les versions touchées.
3. **Exploitation active connue ?** Plisur, non monétisé, n'est pas dans le champ du Cyber Resilience Act
   (`SECURITY.md`) : signalement volontaire au CERT-FR, en suivant quand même les délais de l'article 14 (alerte
   précoce dans les 24 h, notification dans les 72 h, rapport final ; `docs/20_failles_et_signalement.md`).
   Préparer chaque texte ; Guillaume les envoie.
4. Correctif, test de non-régression qui rejoue l'attaque, publication (partie A), avis de sécurité, demande de CVE.
5. Ajouter le cas à `docs/02_failles_des_logiciels_de_transfert.md` et au banc d'attaque.
