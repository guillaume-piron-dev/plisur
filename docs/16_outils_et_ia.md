# 16 — Interconnexions avec les outils et l'intelligence artificielle

Écrit le 21/12/2026, sur une question de Guillaume : « est-ce que tu as prévu ton projet pour les interconnexions avec
des outils, de l'intelligence artificielle ou autre ? ». Réponse honnête : en partie seulement (l'agent de réception
pour les ERP, EXG-29). Ce document comble le reste.

## 1. La règle qui décide de tout

Le serveur ne stocke jamais un fichier en clair (un dépôt simple, du mode A, n'y passe en clair qu'en mémoire, le temps
d'être chiffré) et n'expose qu'OpenSSH (D1 à D7). Donc :

- **rien ne se branche sur le serveur par le réseau** : pas d'API HTTP, pas de webhook sortant, pas de connecteur
  vers un service en ligne. Ce qui sort du serveur passe par des fichiers locaux ou par des commandes que lance
  l'administrateur ;
- **tout ce qui touche au contenu se fait chez le destinataire**, après déchiffrement, sur sa machine, et seulement
  s'il le choisit ;
- **SFTP est l'interface de programmation** : tout outil, script ou robot qui parle SFTP (presque tous) dépose et
  retire déjà, sans rien de plus.

## 2. Ce qui se branche, et où

| Besoin | Comment | Où | Statut |
|---|---|---|---|
| Scripts, robots, tâches planifiées, intégration continue | SFTP avec une clé de compte : `sftp -b` d'OpenSSH, `lftp`, rclone récent ; **pas** les bibliothèques sans échange post-quantique (libssh2 donc curl, paramiko, asyncssh sans liboqs) | côté client | marche aujourd'hui (banc) ; clients mesurés au doc 17 |
| ERP, GED, logiciel métier qui lit un dossier | `plisur-agent` : retire, déchiffre sur place, dépose dans le dossier que lit le logiciel, confirme (EXG-29) | machine du destinataire | phase 2 |
| EDI, factures électroniques | les fichiers EDI (EDIFACT, Factur-X…) passent tels quels, comme n'importe quel fichier ; l'agent les range | côté client | phase 2 |
| Antivirus | impossible sur le serveur (il ne voit que du chiffré) ; Mark-of-the-Web posé à la réception, l'antivirus du poste analyse à l'ouverture ; l'agent peut passer chaque fichier à l'antivirus local avant de le déposer | machine du destinataire | phases 2 et 3 |
| Supervision (Zabbix, Nagios, Centreon…) | `plisur-admin verifier` : code de sortie 0, 1 ou 2, lisible par n'importe quel superviseur ; `--json` : un document JSON (`plisur-verifier v1`), un objet par contrôle, même code de sortie | serveur, en local | **fait** (22/12, #39) |
| SIEM (Wazuh, Splunk, Elastic…) | `plisur-admin journal exporter` (lignes JSON `plisur-journal v1`) et `verifier --syslog` (syslog local), que l'agent du SIEM déjà installé lit ; jamais de nom de fichier d'origine ni d'empreinte du contenu | serveur, en local | **fait** (22/12, #40) |
| Alertes (courriel, messagerie d'équipe) | par la messagerie locale ou le superviseur existant, jamais par Plisur lui-même (ticket #33) | serveur, en local | ticket |
| Annuaire (Active Directory, LDAP) | import des comptes et des clés par `plisur-admin`, depuis un fichier exporté de l'annuaire ; pas de liaison permanente (elle ouvrirait le serveur à l'annuaire) | serveur, en local | **fait** (23/12, #41 : `plisur-admin compte importer`, guide de l'administrateur § 6) |

## 3. L'intelligence artificielle

Le principe vaut aussi pour l'IA : **aucune IA ne voit un fichier sur le serveur**, parce que le serveur lui-même ne le
voit pas. C'est une garantie à donner, pas une limite : « vos fichiers ne servent à entraîner ni à alimenter aucune IA ».

| Usage | Comment, et ce qui le rend sûr | Statut |
|---|---|---|
| Comprendre un bulletin ou un incident | `plisur-admin diagnostic` produit un rapport sans clé, sans nom de fichier ni de compte réel : l'administrateur peut le coller dans une IA ou l'envoyer au support sans rien divulguer | fait le 21/12, prouvé sans secret |
| Classer, extraire, router les fichiers reçus | après déchiffrement (et après l'antivirus), chez le destinataire, par l'agent, avec un modèle **local** (Ollama sur la machine) : `plisur-agent --classer factures,commandes,divers --modele <nom> [--ia 127.0.0.1:11434]` ; désactivé par défaut ; toute adresse qui n'est pas celle de la machine est refusée (jamais un service en ligne) ; le fichier est une donnée : seule une réponse qui est l'un des rangements donnés compte, sinon le fichier reste non classé dans `--vers` ([guide](guides/guide_agent_ia.md)) | **classement fait** (23/12, #42) : 7 tests, dont un serveur local factice et des réponses piégées ; **extraction faite** (23/12) : `--extraire numero,date,montant_ttc,fournisseur`, champs écrits dans `<fichier>.champs.json` à côté du fichier, fichiers texte seulement, 4 tests ; reste l'essai avec un vrai modèle sous Ollama |
| Agents IA qui envoient ou reçoivent des fichiers | `plisur-mcp`, le serveur MCP du client (contacts, fichiers à envoyer, envoyer, recevoir, accusés) : chaque envoi confirmé par une personne dans l'application (MCP `elicitation`, sans elle aucun envoi), destinataires limités aux contacts vérifiés, un seul dossier d'où partir, séparé de celui des reçus, copie confirmée envoyée telle quelle, journal des actions de l'agent ([guide](guides/guide_agent_ia.md)) | **fait** (23/12, #43) : 13 tests du protocole, banc `essai_mcp.sh` |
| Aide à l'administration | le skill de Claude Code du dépôt et la documentation suffisent ; aucune IA dans le serveur | fait (`.claude/skills/`) |
| Développement | Plisur est écrit avec Claude, sous la direction de Guillaume, avec les règles de `CLAUDE.md` ; c'est écrit dans le README | fait |

Ce qu'on ne fera pas : une IA dans le serveur, une analyse du contenu côté serveur, un envoi de fichiers ou de
métadonnées à un service d'IA en ligne par défaut, un agent qui envoie sans confirmation humaine.

## 4. Risques propres à ces interconnexions

- **Chaque connecteur est une surface** : tout passe par le poste du destinataire ou par des fichiers locaux du
  serveur ; rien n'ouvre un port de plus.
- **Un agent IA trompé par un fichier reçu** (injection de consignes dans un document) ne doit rien pouvoir envoyer :
  d'où la confirmation humaine, la liste fermée de destinataires, et un dossier d'envoi séparé de celui des reçus.
  Limite : un agent qui a aussi un terminal ou les fichiers du poste peut lancer `plisur` lui-même ; le guide le dit.
- **Les exports** (JSON, syslog, diagnostic) ne contiennent jamais de nom de fichier d'origine, de contenu ni de clé,
  et sont vérifiés par des tests comme le journal.
