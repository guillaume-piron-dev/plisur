# Politique de sécurité / Security policy

## Statut

Projet **avant tout audit externe** : le serveur, le client et les paquets fonctionnent et sont essayés, mais aucun
prestataire extérieur ne les a relus. La version candidate 0.9.0-rc2 est publiée pour être essayée, sans prise en charge
garantie. N'utilisez pas ce code pour protéger de vrais documents avant la première version auditée.

*Not externally audited: server, client and packages work and are tested, and release candidate 0.9.0-rc2 is published for testing only, without guaranteed support. Do not use this code to protect real
documents before the first audited release.*

## Signaler une vulnérabilité / Reporting a vulnerability

- Ne pas ouvrir de ticket public. / Please do not open a public issue.
- Utiliser le signalement privé de GitHub (*Security → Report a vulnerability*) sur le dépôt.
  / Use GitHub private vulnerability reporting on the repository.
- Indiquer : version ou commit, description, étapes de reproduction, impact estimé.
  / Include: version or commit, description, reproduction steps, estimated impact.

Délais visés, par un seul mainteneur, sans garantie / Target delays, with a single maintainer and no guarantee:

| Étape / Step | Délai / Delay |
|---|---|
| Accusé de réception / Acknowledgement | 3 jours ouvrés / 3 business days |
| Première évaluation / First assessment | 10 jours ouvrés / 10 business days |
| Correctif d'une faille critique / Fix for a critical issue | dès que possible, avis publié avec la correction / as soon as possible, advisory published with the fix |

Plisur est un logiciel libre que son auteur ne monétise pas : à notre lecture (considérants 18 et 19), il n'est pas
mis à disposition sur le marché dans le cadre d'une activité commerciale, au sens du règlement européen sur la
cyberrésilience (CRA). La procédure de `docs/20_failles_et_signalement.md` s'applique quand même : correction,
avis publié avec un identifiant CVE, signalement volontaire au CERT-FR d'une faille exploitée, et les délais de
l'article 14 du CRA si le projet entrait un jour dans son champ. / Plisur is free software that its author does not
monetise: as we read recitals 18 and 19, it is not made available on the market in the course of a commercial
activity under the EU Cyber Resilience Act; the process in
`docs/20_failles_et_signalement.md` applies anyway: fix, advisory with a CVE identifier, voluntary report of an
exploited vulnerability to CERT-FR, and the Article 14 timelines should the project ever fall within the Act.

## Périmètre / Scope

Le modèle de menaces (`docs/03_modele_de_menaces.md`) précise ce que le produit protège et ce qu'il ne promet pas.
/ The threat model (`docs/03_modele_de_menaces.md`) states what the product protects and what it does not promise.
