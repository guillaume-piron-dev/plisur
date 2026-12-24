# Revue de sécurité du code ajouté le 23/12/2026

Faite le 23/12, de 4 h à 4 h 20, ligne de la feuille de route du 26/12, 15 h 43 (« revue de sécurité de tout le code
ajouté »). Relu ligne à ligne, avec pour chaque morceau la question : qui fournit l'entrée, que peut-il obtenir ?

| Code | Entrée venue de | Ce qu'on protège |
|---|---|---|
| `coffre_client::mcp` (protocole de `coffre-mcp`) | l'application de l'agent IA, donc l'agent | que rien ne parte sans une personne ; que rien d'un fichier reçu ne repasse par l'agent |
| `serveur_mcp.rs` (le travail de `coffre-mcp`) | l'agent (noms de contact, de fichier, de compte) | les fichiers du poste hors du dossier d'envoi ; le dossier du client |
| `coffre_client::classement`, `agent.rs` (`--classer`) | le serveur d'IA local ; le contenu des fichiers reçus (donc un correspondant) | que l'IA ne fasse rien d'autre que choisir un rangement ; qu'aucun fichier ne parte en ligne |
| `coffre_admin::sauvegarde::restaurer` (constat C18) | l'administrateur (root) | qu'une clé des accusés en service ne soit jamais écrasée |

## Constat corrigé : les noms trompeurs passaient partout

Un nom comme `facture‮fdp.exe` (avec le caractère U+202E, « forçage de droite à gauche ») s'affiche
`factureexe.pdf` dans l'explorateur de fichiers : un exécutable déguisé en PDF. Ces caractères (marques et forçages
du sens d'écriture, espaces et liants de largeur nulle, séparateurs de ligne, marque d'ordre des octets, étiquettes)
n'étaient refusés nulle part : ni par le serveur au dépôt SFTP, ni par le client à l'ouverture d'un fichier reçu, ni
dans le nom d'un contact, ni dans la question que `coffre-mcp` pose à la personne.

Corrigé, même liste aux deux bouts (`coffre_protocole::chemin::caractere_trompeur`,
`coffre_client::nom::caractere_trompeur`) :

- le serveur refuse le dépôt (le partenaire reçoit une erreur au lieu d'un fichier qui ne s'ouvrirait jamais) ;
- le client refuse d'ouvrir un fichier reçu sous un tel nom, et d'en envoyer un ;
- un nom de contact (carte, identité, kit) ne peut plus en contenir ;
- la question de confirmation et le journal de l'agent les remplacent par « � », en plus.

Les écritures ordinaires restent acceptées (accents, cyrillique, idéogrammes, émoji sans liant). Essais : un test au
serveur, un au client, un sur la question ; banc complet relancé après la correction.

## Ce qui tient, et pourquoi

- **Un envoi sans personne.** Le seul chemin vers `Actions::envoyer` passe par une réponse `elicitation/create` dont
  l'identifiant est celui de la question en cours, l'action `accept` et la case `confirmer` à `true` (booléen, pas
  le texte « true »). Une réponse d'un autre identifiant, une annulation, une fermeture ou une erreur valent non.
  Une application sans capacité de formulaire ne peut rien envoyer. Vérifié par 13 tests, le banc (`essai_mcp.sh`)
  et la cible de fuzzing `agent_ia` : aucun envoi sans question posée et « oui » coché dans l'entrée, sur 100 274
  entrées en 60 s (essai court ; la nuit suivante, en long).
- **Ce qui part est ce qui a été vu.** Le fichier est copié dans le dossier du client avant la question ; la question
  donne sa taille et son SHA-256 ; c'est la copie qui part (le banc modifie l'original pendant la question et
  vérifie que le destinataire reçoit la version confirmée).
- **Hors du dossier d'envoi.** Un nom avec chemin ou un lien symbolique est refusé ; les deux dossiers ne peuvent être
  ni l'un dans l'autre ni dans le dossier du client.
- **Un fichier piégé reçu.** Son contenu n'est jamais rendu à l'agent ; pour le classement, la réponse de l'IA ne vaut
  que si c'est exactement l'un des rangements donnés (le fuzzing le vérifie aussi) ; l'IA ne peut être qu'à une
  adresse de la machine.
- **Restauration (C18).** La clé des accusés n'est remplacée que s'il n'existe ni compte, ni espace de compte, ni
  journal, ni ancienne clé : elle n'a jamais rien signé.

## Ce qui reste, accepté et écrit

1. **Un agent qui a aussi un terminal ou les fichiers du poste** peut lancer `coffre` lui-même, déposer un lien dur
   vers un fichier sensible dans le dossier d'envoi sous un nom anodin, ou échanger le fichier entre la vérification
   et la copie. Hors de portée de `coffre-mcp` : le guide (`docs/guides/guide_agent_ia.md`) dit de ne pas donner
   les deux. La question montre taille et empreinte, pas le contenu.
2. **Une copie d'envoi échoué** reste dans `mcp_attente` du dossier du client jusqu'à ce que la personne reprenne
   l'envoi (le message le dit). Elle est dans le dossier privé de l'utilisateur.
3. **`journal_agent.txt` grossit sans limite** (une ligne courte par appel). À surveiller ; rotation à prévoir si un
   usage réel le demande.
4. **Un autre programme qui écouterait sur 127.0.0.1:11434** à la place d'Ollama recevrait les extraits de texte
   (8 Kio). Il serait déjà sur la machine, avec les mêmes droits que l'utilisateur : rien de plus à protéger ici.

## Suite

- Fuzzing long de la cible `agent_ia` après celui de la nuit (même règle : trois processus au plus, en local).
- Essai de `coffre-agent --classer` avec un vrai modèle sous Ollama, de jour (le poste).
- Les captures et l'essai sur un Windows 11 neuf (ligne du 26/12, 11 h 43) couvriront aussi `coffre-mcp.exe` dans le
  MSI.
