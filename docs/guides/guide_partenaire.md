# Guide du partenaire : déposer des fichiers sur un serveur Plisur

Pour la personne (ou le logiciel) qui envoie des fichiers à une organisation équipée de Plisur. Vous n'installez rien
de Plisur : un logiciel SFTP récent suffit. Chaque fichier que vous déposez est chiffré dès son arrivée pour son
destinataire ; même le serveur ne peut plus le lire.

Ce guide a été suivi tel quel sur un Windows 11 neuf (Windows Sandbox, 23/12) : WinSCP portable, clé créée avec
`ssh-keygen` puis convertie, dépôt par le script du § 6, empreinte fausse refusée, fichier reçu identique par le
destinataire, accusé relevé (§ 7) et vérifié par l'administrateur. [essai : Windows 11 neuf, 4 vérifications sur 4]

## 1. Votre logiciel

Plisur n'accepte que les connexions protégées contre un futur ordinateur quantique (échanges de clés
`mlkem768x25519-sha256` ou `sntrup761x25519-sha512`, ou son ancien nom `sntrup761x25519-sha512@openssh.com`). Mesuré contre un vrai serveur Plisur
([`docs/17`](../17_compatibilite_clients.md)) :

| Vous utilisez | Ça marche ? |
|---|---|
| **WinSCP** 6.5 ou plus récent (Windows, à la souris ou en script) | ✅ sans réglage (6.7.2 essayé) |
| OpenSSH `sftp` 9.0 ou plus récent (Linux, macOS, serveurs) ; `lftp`, qui passe par lui | ✅ (10.0 essayé) |
| L'OpenSSH de Microsoft publié sur GitHub (PowerShell/Win32-OpenSSH), version 10 ou plus | ✅ (10.4 essayé) |
| `rclone` récent, binaire officiel | ✅ (1.76 essayé ; celui de Debian 13, trop ancien, échoue) |
| L'OpenSSH **livré avec Windows** (`C:\Windows\System32\OpenSSH`, version 9.5) | ❌ : prenez WinSCP ou l'OpenSSH de GitHub |
| FileZilla | ❌ probablement (pas d'échange post-quantique, demande ouverte chez FileZilla) : prenez WinSCP |
| `curl`, `paramiko` (Python), les logiciels bâtis sur libssh2 | ❌ : appelez `sftp` d'OpenSSH depuis votre script |

Le message d'un logiciel trop ancien ressemble à « no matching key exchange method found » ou « Unable to exchange
encryption keys ». Si vous ne pouvez vraiment pas en changer, voyez avec l'administrateur du serveur : il a une
solution de dernier recours, moins protégée, compte par compte.

## 2. Ce que vous échangez avec l'administrateur

| Il vous donne | Vous lui donnez |
|---|---|
| l'adresse du serveur et son port (22 par défaut) | votre clé SSH **publique**, de type Ed25519 (§ 3) |
| votre nom de compte | |
| **l'empreinte du serveur** (`SHA256:…`), par un autre chemin que la connexion : de vive voix, par courrier, dans un courriel signé | |

L'empreinte est ce qui vous garantit que vous parlez au bon serveur. Gardez-la : vous la comparerez à la première
connexion (§ 4).

Il n'y a pas de mot de passe : le serveur ne les accepte pas. Seule votre clé ouvre votre compte, et seules les clés
Ed25519 sont acceptées (RSA et ECDSA sont refusées).

## 3. Créer votre clé

**Avec WinSCP** : PuTTYgen est livré avec la version à installer de WinSCP (bouton « Outils » de la fenêtre de
connexion), pas avec la version portable ; sans lui, créez la clé avec `ssh-keygen` (ci-dessous) et convertissez-la.
Dans PuTTYgen, choisissez **EdDSA** (Ed25519), « Generate », bougez la souris, mettez une phrase de passe, puis « Save
private key » : un fichier `.ppk` que vous gardez, et qui ne quitte jamais votre poste. Le cadre du haut, « Public key
for pasting into OpenSSH authorized_keys file », est la clé publique : copiez-la dans un fichier texte et envoyez-la à
l'administrateur.

**Avec OpenSSH** (Linux, macOS, Windows) : pour créer la clé, le `ssh-keygen` livré avec Windows convient, même si son
`sftp` est trop ancien pour se connecter (§ 1). S'il manque (« ssh-keygen n'est pas reconnu ») : Paramètres, Système,
Fonctionnalités facultatives, « Client OpenSSH » ; ou celui de l'OpenSSH de GitHub.

```sh
ssh-keygen -t ed25519 -f ~/.ssh/plisur        # une phrase de passe vous est demandée
cat ~/.ssh/plisur.pub                         # la clé publique, à envoyer à l'administrateur
```

Sous Windows (PowerShell), le dossier d'abord : `mkdir -Force $HOME\.ssh`, puis
`ssh-keygen -t ed25519 -f $HOME\.ssh\plisur`.

Une clé OpenSSH existante se convertit pour WinSCP : `WinSCP.com /keygen <clé> /output=<clé>.ppk`.

**Si l'administrateur vous remet un certificat** (un fichier `…-cert.pub`, valable quelques heures) : posez-le à côté
de votre clé privée, sous le même nom suivi de `-cert.pub` (`~/.ssh/plisur-cert.pub` pour `~/.ssh/plisur`) ; OpenSSH
le présente de lui-même. Avec WinSCP, la conversion de la clé ne le reprend pas : ajoutez-le à votre `.ppk`
(`WinSCP.com /keygen C:\cles\dupont.ppk /certificate=C:\cles\dupont-cert.pub`, à refaire pour chaque nouveau
certificat), ou indiquez-le à part dans la session (Avancé › SSH › Authentification, « Certificat » ; en script,
`-rawsettings DetachedCertificate="C:\cles\dupont-cert.pub"` à la suite de `open`). Expiré, il est refusé : demandez-en
un nouveau. [essayé le 24/12 avec OpenSSH, et avec WinSCP 6.7.2 dans Windows Sandbox : certificat ajouté au `.ppk` et
certificat à part acceptés, certificat expiré et clé seule refusés pour un compte à certificats]

## 4. Première connexion : comparer l'empreinte

Votre logiciel affiche l'empreinte du serveur à la première connexion :

- WinSCP : un avertissement « serveur inconnu », avec l'empreinte de sa clé `ssh-ed25519` ;
- OpenSSH : `ED25519 key fingerprint is SHA256:…`, puis « Are you sure you want to continue connecting? ».

Elle doit être **identique, caractère par caractère**, à celle que l'administrateur vous a donnée. Sinon, répondez non
et appelez-le : quelqu'un se fait peut-être passer pour le serveur. Si un jour votre logiciel signale que l'empreinte
a **changé**, même chose : on ne continue pas.

## 5. Ce que vous voyez sur le serveur

```text
/envoyer/<destinataire>/    déposer, en écriture seule : chiffré pour ce destinataire dès l'arrivée
/accuses/                   lire : vos accusés de réception signés
/recus/                     lire : ce que vous recevez, chiffré (seulement si vous recevez aussi)
```

`/envoyer` contient un dossier par destinataire pour lequel l'administrateur vous a autorisé. Un fichier déposé ne se
relit pas, et une fois la session fermée, il ne se renomme ni ne s'efface plus : il part chiffré, et seul son
destinataire pourra l'ouvrir. Le nom d'origine du fichier ne reste pas en clair sur le serveur.

## 6. Déposer

**WinSCP, à la souris.** « Nouveau site » : protocole **SFTP**, nom d'hôte, numéro de port, nom d'utilisateur, pas de
mot de passe. « Avancé… », « SSH », « Authentification », « Fichier de clé privée » : votre `.ppk`, puis « OK ».
« Sauver… », puis « Connexion ». Ouvrez `/envoyer`, puis le dossier du destinataire, et glissez-y vos fichiers.

<img src="images/winscp_connexion.png" width="640" alt="WinSCP, fenêtre de connexion : protocole SFTP, nom d'hôte plisur.exemple.fr, port 22, nom d'utilisateur dupont, mot de passe vide, boutons « Sauver… » et « Avancé… ».">

<img src="images/winscp_cle.png" width="640" alt="WinSCP, « Paramètres avancés de site » : à gauche « SSH » puis « Authentification » ; à droite, dans « Fichier de clé privée », C:\cles\dupont.ppk.">

(WinSCP 6.7.2 en français, sur un Windows 11 neuf ; les noms sont des exemples.)

Déposez des **fichiers**, pas des dossiers : un dossier est refusé (zippez-le). Si WinSCP propose de « reprendre » un
transfert interrompu, refusez : un dépôt se recommence depuis le début.

**Un envoi annulé.** WinSCP dépose sous un nom temporaire (`.filepart`) : un envoi interrompu n'est jamais remis. Avec
`sftp` d'OpenSSH, un envoi arrêté par Ctrl-C laisse un morceau sous le nom final, que le serveur ne peut pas
distinguer d'un fichier complet : effacez-le (`rm <nom>`) **avant** de quitter, sinon il part.

**WinSCP, en script** (`WinSCP.com`, Windows) :

```bat
WinSCP.com /command ^
  "open sftp://dupont@plisur.exemple.fr/ -privatekey=""C:\cles\dupont.ppk"" -hostkey=""ssh-ed25519 255 <empreinte sans SHA256:>""" ^
  "put ""C:\factures\*.pdf"" /envoyer/cabinet/" ^
  "exit"
```

`-hostkey` fixe l'empreinte attendue : le script refuse tout autre serveur.

Un script ne peut pas taper la phrase de passe de la clé : chargez la clé dans Pageant (livré avec WinSCP) ou dans un
agent SSH (`ssh-add ~/.ssh/plisur`), ou créez pour ce script une clé à lui, sans phrase de passe, lisible de son seul
compte. Avec WinSCP, mettez `"option batch abort"` en première commande : le script s'arrête au lieu d'attendre une
réponse. [essayé le 24/12, WinSCP 6.7.2 dans Windows Sandbox : sans `-hostkey`, arrêt en une seconde (code 1) au lieu de
demander s'il faut croire le serveur ; avec l'empreinte, le dépôt passe]

**OpenSSH** :

```sh
sftp -i ~/.ssh/plisur -P 22 dupont@plisur.exemple.fr
sftp> put facture-2026-12.pdf /envoyer/cabinet/
sftp> bye
```

En script, une fois l'empreinte vérifiée et enregistrée (`~/.ssh/known_hosts`) :

```sh
printf 'put %s /envoyer/cabinet/\nbye\n' facture-2026-12.pdf > lot.txt
sftp -b lot.txt -i ~/.ssh/plisur -o StrictHostKeyChecking=yes dupont@plisur.exemple.fr
```

`sftp -b` s'arrête à la première erreur et le dit par son code de retour : votre script sait si le dépôt a réussi.

Si votre agent SSH garde plusieurs clés, ajoutez `-o IdentitiesOnly=yes` à `sftp` : le serveur n'accepte que trois
essais de clé, et `ssh` propose celles de l'agent avant celle de `-i`.

Un dépôt coupé en route (liaison perdue) est abandonné par le serveur, rien n'en reste : recommencez-le en
entier. Taille maximale d'un fichier : 10 Gio, sauf réglage contraire de l'administrateur.

## 7. Vos accusés de réception

Quand le serveur a remis votre fichier dans la boîte du destinataire (en général moins d'une minute après la fin de
votre session), un accusé signé par le serveur apparaît dans `/accuses/`, sous le nom `<identifiant>.accuse`. C'est un
petit texte : identifiant du dépôt, votre compte, le destinataire, la taille et l'empreinte du fichier chiffré, la
date de remise, le maillon du journal du serveur qui l'inscrit, et deux signatures. Il ne contient ni le nom ni le
contenu de votre fichier.

Ce qu'il prouve : qu'un dépôt de votre compte, de cette taille chiffrée, a été remis à ce destinataire à cette heure.
Il ne prouve pas que le destinataire l'a ouvert. Pour relier un accusé à un fichier précis, notez l'heure de chaque
dépôt, ou demandez au destinataire l'empreinte qu'il lit dans le manifeste. Avec le client Plisur (envoi chiffré sur
votre poste), l'accusé est rattaché à chaque envoi.

Téléchargez-le et gardez-le : c'est votre preuve de remise. Le serveur garde les accusés selon sa durée de
conservation (un an par défaut), puis les efface.

```sh
sftp> ls /accuses
sftp> get /accuses/<identifiant>.accuse
```

Le vérifier : l'administrateur le fait avec `plisur-admin accuse verifier`. Si vous utilisez le client Plisur, il
vérifie vos accusés lui-même (`plisur accuses`), avec la clé publique des accusés que l'administrateur vous a donnée.

## 8. Quand ça ne va pas

| Message | Ce que ça veut dire |
|---|---|
| « no matching key exchange method found », « Unable to exchange encryption keys » | votre logiciel n'a pas le post-quantique : § 1 |
| « Permission denied (publickey) » | votre clé n'est pas Ed25519, ou ce n'est pas celle que l'administrateur a enregistrée |
| « REMOTE HOST IDENTIFICATION HAS CHANGED », ou WinSCP : la clé du serveur ne correspond pas | **arrêtez**, appelez l'administrateur (§ 4) |
| « Too many authentication failures » | votre agent SSH a proposé d'autres clés avant la bonne : ajoutez `-o IdentitiesOnly=yes` (§ 6) |
| « Permission denied » en déposant | vous déposez un dossier (zippez-le), le dossier n'est pas celui d'un destinataire autorisé, ou vous tentez de relire ou de renommer un dépôt |
| La connexion est refusée alors que tout marchait la veille | le serveur s'est peut-être fermé lui-même après un contrôle ; il en avertit l'administrateur, prévenez-le aussi |
