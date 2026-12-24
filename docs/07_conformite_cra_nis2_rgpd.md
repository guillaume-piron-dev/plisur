# 07 — Conformité : CRA, NIS2, RGPD

Ce document n'est pas un avis juridique ; il liste ce qu'il faut prévoir dans le produit et dans l'organisation.
À faire valider par un juriste.

## 1. Cyber Resilience Act (règlement (UE) 2024/2847)

**Mise à jour du 23/12/2026** : depuis la décision du 22/12 (aucune vente, AGPL), Plisur est un logiciel libre que son
auteur ne monétise pas, donc **hors du champ du CRA** ; ce qui l'y ferait entrer, la procédure appliquée
volontairement et les délais de l'article 14 : `docs/20_failles_et_signalement.md`. La suite de cette section reste
valable pour un intégrateur qui vendrait Plisur, ou si le projet était un jour monétisé.

- **Depuis le 11 septembre 2026** : tout fabricant d'un produit avec éléments numériques mis sur le marché de l'UE
  doit signaler à l'ENISA (plate-forme unique de signalement) et au CSIRT compétent les vulnérabilités **activement
  exploitées** et les incidents graves touchant son produit, selon un calendrier par étapes (alerte précoce, puis
  notification, puis rapport final). Les manquements peuvent coûter jusqu'à 15 M€ ou 2,5 % du chiffre d'affaires
  mondial.
- **11 décembre 2027** : application complète : exigences essentielles de l'annexe I (sécurité par défaut, gestion
  des vulnérabilités pendant toute la période de support, mises à jour de sécurité), SBOM lisible par machine,
  évaluation de conformité, marquage CE.
- **Catégorie probable** : « par défaut » (auto-évaluation). Les produits « importants » de classe I (annexe III)
  visent notamment la gestion des identités et des accès privilégiés, les navigateurs, les gestionnaires de mots de
  passe, les antivirus, les VPN, les systèmes de gestion de réseau, les SIEM, les PKI ; un serveur de transfert de
  fichiers n'y figure pas en tant que tel. **À vérifier** avec le règlement d'exécution (UE) 2025/2392 qui décrit ces
  catégories techniquement, car des fonctions d'authentification ou de contrôle d'accès pourraient rapprocher le
  produit de la classe I.

Ce que le projet prévoit dès maintenant :

| Obligation | Dans le projet |
|---|---|
| Sécurité dès la conception, analyse de risques documentée | docs 02, 03, 04, 06 de ce dossier |
| Gestion des vulnérabilités, divulgation coordonnée | `SECURITY.md`, `security.txt`, adresse dédiée, skill `veille-failles-transfert` |
| SBOM | SPDX (JSON) généré par la CI à chaque modification (workflow « Sécurité », syft), à publier avec chaque version (EXG-22) |
| Mises à jour de sécurité pendant la période de support | canal de mise à jour signé ; durée de support à annoncer (au moins 5 ans) |
| Signalement en 24 h d'une vulnérabilité exploitée | procédure écrite (`docs/20_failles_et_signalement.md` § 4) ; compte sur la plate-forme de l'ENISA seulement si le projet entre dans le champ |

## 2. NIS2 en France (« loi Résilience »)

- Le Parlement a définitivement adopté le 14 et le 15 décembre 2026 la loi relative à la résilience des
  infrastructures critiques et au renforcement de la cybersécurité, qui transpose NIS2 (ainsi que REC et l'adaptation
  à DORA). Plus de 15 000 organisations sont concernées. Le Référentiel Cyber France (ReCyF) de l'ANSSI, publié en
  version de travail en mars 2026, sert de guide de mise en conformité.
- Le produit n'est pas lui-même soumis à NIS2, mais **ses clients le sont** : ils devront justifier la sécurité de
  leurs fournisseurs (chaîne d'approvisionnement). Les docs 02 à 06 et un audit externe leur donnent de quoi le
  faire.

## 3. RGPD

- Les fichiers transférés contiennent souvent des données personnelles, parfois sensibles (santé, justice, paie).
- **Rôles** : l'organisation qui installe Plisur est responsable de traitement ; celui qui hébergerait le service pour
  elle serait sous-traitant (contrat article 28) ; le logiciel installé chez elle ne donne accès aux données à personne
  d'autre.
- Le chiffrement de bout en bout avec clés détenues par les utilisateurs est une mesure technique forte (article 32)
  et réduit le risque en cas de violation (article 34 : notification aux personnes non nécessaire si les données sont
  inintelligibles pour l'attaquant).
- Journaux : le journal chaîné de Plisur contient des identifiants de comptes, des tailles et des empreintes, jamais
  de nom de fichier (EXG-15) ni d'adresse IP ; les adresses IP sont dans le journal d'OpenSSH, tenu par le système
  (sa durée est celle de journald ou de rsyslog, que l'administrateur règle, par exemple `MaxRetentionSec=` dans
  `journald.conf`).
- **Durées de conservation** (ticket #38, EXG-32), réglables dans `/etc/plisur/conservation.txt`, appliquées chaque
  jour par `plisur-facteur conservation` :
  - un chiffré remis que le destinataire n'a jamais retiré, ou un dépôt retenu (relation retirée), est effacé après
    **30 jours** (`fichiers`) ;
  - les maillons du journal et les accusés gardés sur le serveur, après **365 jours** (`traces`) : le haut de la
    fourchette de six mois à un an que la CNIL recommande pour les traces (délibération n° 2021-122 du
    14 octobre 2021), qui admet jusqu'à trois ans avec une raison écrite ;
  - jamais un élément encore utile à la vérification : un maillon dont le fichier attend encore reste, un accusé
    part avec son maillon et jamais avant, le journal garde une ancre (doc 04 § 5) ;
  - `0` : jamais effacé, au choix du responsable de traitement (le client), qui écrit alors sa raison.
  Sur le poste, les accusés et `depots.txt` sont la preuve de l'expéditeur : ils ne sont retirés que sur sa demande
  (`plisur accuses ranger <jours>`) ; l'historique des reçus garde les 1 000 derniers.
- **Données de santé** : héberger des données de santé pour le compte de professionnels de santé relève de la
  certification HDS : à l'hébergeur de l'avoir ; installé chez le professionnel lui-même, Plisur n'est pas un
  hébergement.

## 3 bis. Moyens de cryptologie (loi pour la confiance dans l'économie numérique)

- L'utilisation est libre. La **fourniture** en France d'un moyen de cryptologie qui assure la confidentialité est
  soumise, sauf exception, à **déclaration préalable auprès de l'ANSSI** (articles 30 et 31 de la loi n° 2004-575 ;
  décret 2007-663) : dossier déposé au moins un mois avant l'opération, en ligne (« Déclaration relative à un moyen de
  cryptologie »), par le fournisseur. Sanctions pénales en cas de manquement.
- Plisur chiffre pour la confidentialité : **déclaration à faire par Guillaume**. Son choix (23/12, 8 h 50) : contact
  tôt, déclaration à la fin. Le dossier pour l'ANSSI (cible de sécurité au format CSPN, question écrite) est préparé
  dès maintenant (`docs/21_dossier_secteur_public.md`) et envoyé quand il le veut ; il déclare **une fois Plisur fini,
  testé et corrigé par des humains**. Reste à lui de voir si une publication gratuite sous AGPL, encore en développement, est déjà une fourniture.
  Exemple : Debian a déclaré et publie l'attestation de l'ANSSI.
- Exportation hors de l'Union : règlement (UE) 2021/821 (catégorie 5 partie 2) ; un logiciel dont le code est public
  relève en principe de la note générale sur le logiciel ; à confirmer.

## 4. Pour plus tard

- **CSPN** (certification de premier niveau de l'ANSSI) : utile pour le secteur public ; à envisager après un
  premier audit externe.
- **Qualification SecNumCloud** : seulement pour un service hébergé qui viserait les administrations ; très lourd.
