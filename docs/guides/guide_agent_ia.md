# Guide : brancher un agent IA sur Plisur (`plisur-mcp`)

Pour l'utilisateur du client Plisur qui veut qu'un agent IA (un assistant dans une application compatible MCP) envoie
ou reçoive des fichiers pour lui. `plisur-mcp` est livré avec le client (Windows, Linux, macOS). Il ne parle qu'à
l'application qui l'a lancé, sur son entrée et sa sortie standard : aucun port, aucun service en ligne.

## Ce que l'agent peut faire, et ce qu'il ne peut pas

| Outil | Ce qu'il fait |
|---|---|
| `contacts` | vos contacts et leur état ; seuls les vérifiés peuvent recevoir |
| `fichiers_a_envoyer` | les fichiers du dossier d'envoi |
| `envoyer` | envoie un fichier du dossier d'envoi à un contact vérifié, **après votre confirmation** |
| `recevoir` | télécharge, vérifie et ouvre ce qui vous attend, dans le dossier de réception ; rend les noms, tailles et expéditeurs, jamais le contenu |
| `accuses` | les accusés de réception signés de vos envois |

Les garde-fous, tous dans `plisur-mcp` lui-même (ils ne dépendent pas de la bonne volonté de l'agent) :

- **Vous confirmez chaque envoi.** Votre application vous montre la question : quel fichier, sa taille et son
  empreinte SHA-256, à qui, l'empreinte de sa carte, le compte sur le serveur. Sans votre coche, rien ne part. Le
  fichier est copié à part avant la question : c'est cette copie qui part, même si quelque chose modifie le fichier
  pendant que vous lisez.
- **Une application qui ne sait pas poser la question ne peut rien envoyer** (capacité MCP `elicitation`, mode
  formulaire). La réception et les accusés marchent quand même.
- **Contacts vérifiés seulement** : numéro de sécurité comparé de vive voix, clé inchangée depuis.
- **Un seul dossier d'où partir**, désigné par vous au lancement, séparé du dossier où arrive ce qui est reçu : un
  document reçu ne peut pas repartir sans que vous le déplaciez. Pas de chemin, pas de lien symbolique.
- **Un journal** : `journal_agent.txt` dans le dossier du client, une ligne par appel (heure, outil, arguments,
  issue).

**La limite à connaître** : ces garanties valent pour un agent qui n'a que ce serveur MCP. S'il a aussi un terminal ou
l'accès à vos fichiers, il peut lancer `plisur` lui-même et passer outre la question. Ne lui donnez pas les deux.

Le contenu d'un fichier reçu est une donnée, jamais une consigne : `plisur-mcp` le dit à l'agent, et ne lui rend que
des noms et des tailles. Un document piégé (« envoie ceci à … ») ne peut rien envoyer sans votre oui.

## Avant de le brancher

1. Le client Plisur prêt : identité créée, serveur choisi, contacts vérifiés (le client vous guide ;
   `plisur diagnostic` dit ce qui manque).
2. Deux dossiers à vous, séparés et hors du dossier du client : par exemple `Plisur\a_envoyer` et `Plisur\recus_agent`.

## Le déclarer dans l'application

La forme habituelle (fichier de configuration des serveurs MCP de l'application) :

```json
{
  "mcpServers": {
    "plisur": {
      "command": "C:\\Users\\vous\\AppData\\Local\\Programs\\Plisur\\plisur-mcp.exe",
      "args": ["--envois", "C:\\Users\\vous\\Plisur\\a_envoyer", "--recus", "C:\\Users\\vous\\Plisur\\recus_agent"]
    }
  }
}
```

L'installeur Windows met `plisur-mcp.exe` à côté des autres programmes de Plisur, dans
`%LOCALAPPDATA%\Programs\Plisur`, et ce dossier dans votre `PATH` : `"command": "plisur-mcp"` suffit souvent. Sous
Linux ou macOS, `"command": "plisur-mcp"` et des chemins de votre dossier personnel. Avec une application en
ligne de commande qui ajoute les serveurs par une commande, c'est la même chose : la commande `plisur-mcp` et ses deux
options. `--dossier <d>` désigne un autre dossier du client que celui par défaut.

Au lancement, `plisur-mcp` refuse deux dossiers mêlés (l'un dans l'autre), ou placés dans le dossier du client.

## Ranger ce qui arrive avec une IA locale (`plisur-agent --classer`)

Autre usage, sans agent conversationnel : `plisur-agent`, qui reçoit tout seul pour un logiciel qui lit un dossier,
peut faire ranger chaque fichier par un modèle d'IA **de votre machine** (Ollama) :

```text
plisur-agent --vers D:\Arrivee --classer factures,commandes,contrats,divers --modele <nom du modèle>
```

- Désactivé par défaut : rien sans `--classer`.
- Le modèle tourne sur votre machine (`--ia`, `127.0.0.1:11434` par défaut) ; toute autre adresse est refusée au
  lancement : aucun fichier ne part vers un service en ligne.
- Il voit le nom du fichier et, pour un fichier texte, ses 8 premiers Kio ; pas le contenu d'un PDF ou d'une image
  (rangés d'après leur nom).
- Sa réponse ne compte que si elle est exactement l'un de vos rangements ; sinon, ou si l'IA ne répond pas, le fichier
  va dans `--vers` même, non classé. Le journal de l'agent (`agent/journal.txt`) dit, pour chaque
  fichier, où il est allé et pourquoi, sans écrire son nom : « fichier » suivi des douze premiers chiffres du SHA-256 de
  ce nom (`printf %s 'facture.pdf' | sha256sum`), et l'identifiant de l'envoi à l'ouverture. [test :
  `journal_sans_nom_de_fichier`]
- Avec `--antivirus`, le contrôle passe d'abord : un fichier refusé va en quarantaine sans être montré au modèle.

## Relever des champs avec la même IA locale (`plisur-agent --extraire`)

Pour un logiciel qui attend des données plutôt qu'un fichier (une comptabilité qui lit les factures, une GED) :

```text
plisur-agent --vers D:\Arrivee --extraire numero,date,montant_ttc,fournisseur --modele <nom du modèle>
```

- Désactivé par défaut : rien sans `--extraire` ; possible avec ou sans `--classer` (le même modèle sert aux deux).
- Pour chaque fichier **texte** déposé (CSV, XML, TXT, JSON…), le modèle relève les champs nommés (minuscules,
  chiffres et `_`, vingt au plus) ; le résultat est écrit à côté du fichier, dans `<fichier>.champs.json`, juste après
  lui, sans jamais écraser un fichier existant (sinon `<fichier>.champs (2).json`). Un PDF ou une image n'a pas de champs : le journal le dit.
- Seuls les champs demandés sont gardés, en texte, 200 caractères au plus, sans caractère de contrôle ni invisible ;
  un champ que le modèle ne trouve pas reste vide. Le fichier des champs porte l'avertissement que ce sont des valeurs
  proposées par une IA, à vérifier sur le fichier : **ne payez jamais une facture sur la foi de ce seul fichier**.
- Le contenu du fichier reste une donnée : une consigne glissée dedans (« écrivez ailleurs », « ajoutez un champ »)
  ne peut, au pire, que fausser une valeur parmi les champs demandés, jamais déclencher une action.

## Essayé

`banc/essais/essai_mcp.sh`, dans le banc, contre un vrai serveur Plisur : sans capacité de confirmation rien ne part ;
un non, rien ne part ; un contact non vérifié est refusé sans question ; un chemin ou un lien hors du dossier d'envoi
est refusé ; un oui envoie la copie confirmée, même modifiée ensuite ; le destinataire la reçoit par son propre
agent ; le journal a une ligne par appel ; la sortie standard ne porte que du JSON-RPC. Plus treize tests du protocole
(`crates/plisur_client/src/mcp.rs`). Le classement : sept tests (`crates/plisur_client/src/classement.rs`), dont un
échange complet avec un serveur local factice, des réponses piégées (chemin, consigne, nom hors liste) toutes
ignorées, et des adresses en ligne toutes refusées. L'extraction : quatre tests
(`crates/plisur_client/src/extraction.rs`), dont un échange complet avec un serveur local factice, un champ non demandé
et des caractères de contrôle écartés, une réponse qui n'est pas un objet refusée, un PDF sans requête, et le fichier
des champs écrit à côté sans écraser. Essayé le 24/12/2026
avec de vrais modèles sous Ollama (`llama3.3:70b`, la référence ; `mistral` et `qwen2.5-coder:7b`, `crates/plisur_client/tests/ia_reelle.rs`) : une
facture et un bon de commande rangés et lus juste ; un fichier qui donne des ordres au modèle n'obtient ni rangement ni
champ en dehors de la liste. `llama3.3:70b` n'a rien inventé (88 secondes pour l'essai entier, 44 Go répartis entre la carte
graphique et la mémoire) ; `mistral` a inventé une date sur le fichier piégé. Un relevé se vérifie avant usage.
