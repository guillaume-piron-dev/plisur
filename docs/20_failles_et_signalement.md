# 20 — Failles : recevoir, corriger, avertir, signaler

Ce document n'est pas un avis juridique. Il décrit ce que le projet fait d'une faille de sécurité, du signalement à
l'avis publié, et ce que le règlement européen sur la cyberrésilience (CRA, règlement (UE) 2024/2847) en exige ou non.
Établi le 23/12/2026, d'après les sources citées au § 5.

## 1. Le projet au regard du CRA

- **Aujourd'hui, Plisur est hors du champ du CRA.** Décision de Guillaume du 22/12 : aucune vente, licence AGPL,
  contributions sous DCO (`docs/decisions.md`). Le CRA ne vise le logiciel libre que s'il est mis à disposition dans le
  cadre d'une activité commerciale ; un logiciel libre que son auteur ne monétise pas n'en relève pas, et les
  orientations publiées par la Commission le 27/07/2026 rangent hors du champ la personne physique qui en offre une
  version gratuite.
- **Ce qui ferait entrer Plisur dans le champ** : le monétiser de quelque manière (prix, abonnement, support ou
  hébergement payants liés au logiciel, y compris par l'auteur lui-même), ou qu'une personne morale le
  soutienne durablement pour un usage commercial (« gardien » de logiciel libre, régime allégé). Une telle décision
  revient à Guillaume ; elle déclencherait les obligations du § 4 dès le jour même, et celles de l'annexe I au
  11/12/2027.
- **Un intégrateur qui vend Plisur** (dans un produit, un service, un appareil) devient lui-même fabricant au sens du
  CRA pour ce qu'il met sur le marché ; ce document et le § 3 lui donnent de quoi s'appuyer sur le projet.

En attendant, le projet applique **volontairement** la procédure ci-dessous : elle est aussi ce que ses utilisateurs
soumis à NIS2 attendent d'un fournisseur (doc 07 § 2).

## 2. Recevoir

- **Par où** : le signalement privé de GitHub sur le dépôt public (*Security → Report a vulnerability*), annoncé par
  `SECURITY.md` et par le `security.txt` du site (RFC 9116, produit par `cargo xtask security-txt`, valable 364 jours,
  régénéré à chaque publication du site). Jamais de ticket public pour une faille.
- **Délais visés** (`SECURITY.md`), sans garantie, avec un seul mainteneur : accusé de réception sous 3 jours ouvrés,
  première évaluation sous 10 jours ouvrés.
- **Qui** : Guillaume, seul mainteneur. Personne d'autre ne lit les signalements privés.

## 3. Corriger et avertir

1. **Reproduire** dans le banc (`banc/essais/`), puis écrire l'essai qui échoue tant que la faille est là.
2. **Évaluer** : CVSS 4.0, versions touchées, existe-t-il une exploitation connue (§ 4) ?
3. **Corriger** dans une branche privée (*security advisory* de GitHub, fourche temporaire privée), revue, banc vert.
4. **Publier ensemble** : la version corrigée (signée, sommes de contrôle, SBOM, doc 18 § 3), l'avis de sécurité sur le
   dépôt, avec l'identifiant CVE demandé par GitHub (autorité de numérotation), et le crédit au découvreur s'il le
   souhaite. L'avis dit : ce qui est touché, ce qu'il faut faire, ce qu'un attaquant a pu obtenir, comment le vérifier
   (`plisur-admin verifier`, journal chaîné, accusés).
5. **Avertir les utilisateurs connus** : la sonde externe (`sonde/`) et `plisur-admin verifier` disent déjà une
   configuration qui dérive ; l'avis s'y réfère quand c'est utile.
6. **Garder la trace** : un fichier par faille dans `revues/` (dates, décisions, échanges), pour le § 4 et pour
   l'audit externe (#20).

## 4. Une faille exploitée

- **Toujours** : avis publié dès qu'une mesure de protection existe (correctif, ou contournement si le correctif tarde),
  et signalement volontaire au CERT-FR, le centre gouvernemental de veille et de réponse aux attaques informatiques.
- **Si Plisur entre un jour dans le champ du CRA** (§ 1), l'article 14 s'applique depuis le 11/09/2026 : par la
  plate-forme unique de signalement de l'ENISA, qui transmet au CSIRT coordinateur de l'État membre et à l'ENISA,
  - une **alerte précoce sous 24 h** après en avoir eu connaissance (États membres où le produit est disponible, si
    on les connaît) ;
  - une **notification sous 72 h** (le produit, la nature de l'exploitation, les mesures prises et celles que les
    utilisateurs peuvent prendre) ;
  - un **rapport final au plus tard 14 jours après** la mise à disposition d'une mesure corrective (un mois pour un
    incident grave) ;
  - et l'information des utilisateurs touchés.
  Ce qu'il faudrait alors : un compte sur la plate-forme au nom du fabricant (Guillaume ou sa structure), à ouvrir le
  jour où la décision de monétiser est prise, pas avant.

## 5. Sources

- Commission européenne, *Cyber Resilience Act – Open source* : seul le logiciel libre fourni dans le cadre d'une
  activité commerciale est visé ; un logiciel libre que son fabricant ne monétise pas n'en relève pas.
  <https://digital-strategy.ec.europa.eu/en/policies/cra-open-source>
- Commission européenne, *CRA reporting* : 24 h, 72 h, 14 jours (vulnérabilités), un mois (incidents graves), par la
  plate-forme unique. <https://digital-strategy.ec.europa.eu/en/policies/cra-reporting>
- ENISA, *Single Reporting Platform* : obligations de signalement depuis le 11/09/2026.
  <https://www.enisa.europa.eu/topics/product-security-and-certification/single-reporting-platform-srp>
- Orrick, 08/09/2026, sur les orientations de la Commission du 27/07/2026 : la personne physique qui offre une version
  gratuite est hors du champ.
  <https://www.orrick.com/en/Insights/2026/09/EU-Cyber-Resilience-Act-New-Guidance-Clarifies-Scope-Reporting>
- RFC 9116, *A File Format to Aid in Security Vulnerability Disclosure* (`security.txt`).
