# Guide du destinataire : recevoir des fichiers avec Plisur

Pour la personne (ou le service) qui reçoit des fichiers déposés par des partenaires sur un serveur Plisur : un
cabinet, une comptabilité, un service achats. Vous installez le client Plisur sur votre poste ; c'est là, et nulle part
ailleurs, que vos fichiers redeviennent lisibles.

Le parcours Windows de ce guide (§ 1 à 5) a été suivi sur un Windows 11 neuf le 23/12, avec un vrai serveur en conteneur.
Le reste (envoyer, export des accusés, ouvrir sans Plisur) ne l'a pas encore été d'un bout à l'autre. Ses commandes sont essayées par le banc du
client (`banc/essais/essai_client_plisur.sh`, 16 vérifications) et, sous Windows, par le parcours des guides dans
Windows Sandbox (identité, carte, clé SSH, kit, réception d'un fichier déposé avec WinSCP). [banc : client, 16 vérifications sur 16 ;
essai : Windows 11 neuf, parcours des guides]

> **Statut** : avant tout audit. Rien n'est encore prêt pour protéger de vrais documents : il manque l'audit externe et un
> pilote (README, « Ce qui est prévu »).

## 1. Installer

- **Windows 11** : l'installeur `Plisur-<version>-x64.msi` s'installe pour votre seul compte, sans droits
  d'administrateur. Tant que les versions ne sont pas signées, Windows SmartScreen affiche un avertissement
  ([doc 18](../18_parcours_de_bout_en_bout.md) § 5) : vérifiez d'abord la somme de contrôle publiée avec la version.
  Deux programmes sont installés : `plisur-interface` (la fenêtre : Envoyer, Reçus, Envoyés, Accusés, Contacts, Clé
  et récupération) et `plisur` (la ligne de commande de ce guide).
- **Linux** : les programmes `plisur` et `plisur-interface` des versions publiées (compilés pour glibc 2.28 et plus).
- **macOS** : le client se compile et passe ses tests sur un vrai Mac (celui de l'intégration continue), mais personne
  dans le projet ne l'a encore essayé à la main ([#18](../../../../issues/18)). Aucun paquet : `cargo build --release -p
  plisur_client -p plisur_interface` depuis le code.
- **Avant la première version publiée** : aucun fichier à télécharger. Le client se construit depuis le code, avec les
  prérequis de [CONTRIBUTING](../../CONTRIBUTING.md).

Le client range ses données dans le dossier de données de votre compte ; `--dossier <d>` ou la variable
`PLISUR_DOSSIER` en choisit un autre.

## 2. Créer votre identité et garder votre kit

```sh
plisur identite creer --nom cabinet
```

Le client crée sur ce poste votre identité : une clé de réception `age` post-quantique et une clé de signature
(Ed25519 et ML-DSA-65) ; votre clé SSH (Ed25519) est créée sur le poste la première fois que vous la demandez (§ 3).
Sous Windows, ces clés sont protégées par DPAPI. Rien n'est créé sur le serveur. Il écrit aussi un **kit de récupération** et vous dit où :

1. enregistrez-en une copie lisible sur une clé USB : `plisur kit enregistrer <dossier>` ; imprimez-la ou recopiez-la si
   vous préférez le papier ;
2. vérifiez votre copie : `plisur kit verifier <fichier>` ;
3. rangez-la loin de ce poste : elle est en clair, qui la lit peut ouvrir vos fichiers ;
4. retirez ensuite le kit du poste : `plisur kit effacer` (refusé tant qu'aucune copie n'est vérifiée).

Sur le poste, le kit est protégé comme vos clés (DPAPI sous Windows ; fichier réservé à votre compte ailleurs). Celui
qu'une version d'avant avait laissé en clair est protégé à la première ouverture. Tout se fait aussi à l'écran, onglet
**Clé et récupération**. [tests : `copie_lisible_ailleurs_puis_original_efface`,
`kit_copie_verifie_puis_efface_de_l_ecran`]

Vérifiez bien la copie, pas le fichier d'origine : le client note la date de la dernière copie vérifiée, et
`plisur diagnostic` comme l'onglet **Clé et récupération** avertissent tant qu'il n'y en a aucune. Après une mise à jour,
cet avis paraît une fois pour les identités plus anciennes : vérifiez votre copie, il disparaît.

C'est le seul moyen de rouvrir vos fichiers si ce poste est perdu. [banc : client, `kit_de_recuperation`]

## 3. Ce que vous remettez à l'administrateur

Deux fichiers, qui ne contiennent que des clés publiques : vos deux clés de réception (celle de votre identité et
celle de votre kit) et votre clé SSH.

Linux :

```sh
plisur identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > cabinet_age.pub
plisur identite cle-ssh > cabinet_ssh.pub
```

Windows (PowerShell ; le `>` de Windows PowerShell écrirait de l'UTF-16, que le serveur refuse) :

```powershell
plisur identite carte | Where-Object { $_ -match '^(age|recuperation): ' } |
  ForEach-Object { ($_ -split ' ', 2)[1] } | Set-Content -Encoding ascii cabinet_age.pub
plisur identite cle-ssh | Set-Content -Encoding ascii cabinet_ssh.pub
```

L'administrateur crée votre compte avec ces deux fichiers ([guide de l'administrateur](guide_administrateur.md) § 6).
Si vous voulez aussi **envoyer** des fichiers chiffrés depuis votre poste (§ 6), dites-le-lui : votre compte doit être
créé avec `--plisur`.

## 4. Choisir votre serveur

L'administrateur vous donne l'adresse, le port, votre nom de compte et l'**empreinte** de la clé du serveur
(`SHA256:…`), par un autre chemin que le courriel qui annonce le serveur (de vive voix, au téléphone, sur papier) :

```sh
plisur serveur choisir sftp.example.fr 22 cabinet SHA256:…
plisur serveur voir
```

Le client n'accepte jamais une clé de serveur « à la première vue » : une empreinte fausse est refusée.
[banc : client, `empreinte_fausse_refusee`]

## 5. Recevoir et ouvrir

```sh
plisur recevoir --vers <dossier>
```

Le client télécharge ce qui vous attend sur le serveur, le vérifie, l'ouvre dans `<dossier>`, puis l'efface sur le
serveur. Avec `--garder`, il l'y laisse. Une seconde réception ne crée pas de doublon. Dans la fenêtre, c'est l'onglet
**Reçus**. [banc : client, `recevoir_verifie_ouvre_et_efface`, `seconde_reception_sans_doublon`]

L'onglet **Reçus** montre un tableau (fichier, expéditeur, heure de réception à l'heure de votre poste, état) : un
fichier est « Nouveau » tant que vous ne l'avez pas ouvert, affiché ou enregistré depuis la fenêtre, puis « Ouvert » ;
l'onglet compte les nouveaux (après la mise à jour qui apporte cet état, les fichiers reçus avant elle sont tous
« Nouveau » : Plisur ne sait pas lesquels vous aviez déjà ouverts). Pour le fichier choisi : **Ouvrir le fichier** (avec son programme habituel),
**Afficher dans le dossier**, **Enregistrer déchiffré dans…** (une copie dans le dossier de votre choix, sans rien
écraser, avec la même marque « venu d'Internet » sous Windows). Un fichier qui peut lancer un programme (`.exe`,
`.msi`, `.lnk`, `.ps1`, `.js`… la liste d'Outlook) ne s'ouvre pas d'un clic : vérifiez d'abord auprès de l'expéditeur
qu'il vous l'a bien envoyé. [tests d'écran : `recus_en_tableau_nouveau_ou_ouvert_et_compte_des_nouveaux`,
`recu_choisi_s_ouvre_s_affiche_ou_s_enregistre_ailleurs`, `copie_ouverture_et_kit_sur_le_poste`]

L'onglet **Clé et récupération** dit comment vos clés sont protégées sur ce poste, vous avertit tant que le fichier du
kit y est encore, et vérifie votre copie du kit (le même contrôle que `plisur kit verifier`).

Le compte rendu et le détail d'un reçu disent **quand le fichier a été envoyé**, d'après l'expéditeur qui l'a signé, et
avertissent s'il a mis plus de 30 jours à vous parvenir : demandez alors si c'est encore la bonne version. Un envoi déjà
ouvert que le serveur présenterait de nouveau n'est pas rouvert : une ligne `AVIS` le dit. [test :
`ancien_envoi_represente_pas_rouvert`]

Un nom qui tromperait est changé à l'arrivée, et une ligne `AVIS` le dit : un caractère invisible ou une longue suite
d'espaces devient « _ » ; un fichier que l'ordinateur interprète sans qu'on l'ouvre, ou dont il cache le type
(`desktop.ini`, `.lnk`, `.url`, `.library-ms`…), reçoit `.a_verifier` à la fin. Le contenu ne change pas. [tests :
`noms_trompeurs_neutralises_a_l_arrivee`, `nom_trompeur_change_a_l_arrivee_et_dit`]

Un fichier effacé du serveur ne laisse sur le poste qu'un repère vide (pour ne pas le retélécharger) : sa copie chiffrée
ne prend plus de place. `plisur diagnostic` dit la place prise par le client. [banc : client,
`copies_videes_apres_effacement`]

**Depuis un dossier** (une clé USB, un partage) : `plisur ouvrir --depuis <dossier> --vers <dossier>` vérifie et ouvre
de la même façon, et l'écran **Reçus** le montre aussi. Un dépôt sans signature trouvé là est dit « d'origine inconnue » :
n'importe qui a pu le fabriquer, même s'il cite un compte. [banc : client, `ouvrir_depuis_un_dossier_note_l_historique`]

**Poste perdu, ou poste neuf** : le kit rouvre vos fichiers, mais il ne vous connecte pas au serveur, qui ne connaît
encore que les clés de l'ancien poste. Dans l'ordre :

1. si le poste est perdu ou volé, prévenez tout de suite l'administrateur : il ferme l'accès de l'ancien ;
2. installez le client et créez une nouvelle identité (§ 2) ; elle a son propre kit, à ranger comme le premier, sans
   jeter l'ancien ;
3. remettez vos nouvelles clés à l'administrateur (§ 3), et attendez qu'il les ait mises en place ;
4. choisissez votre serveur, avec la même empreinte qu'avant (§ 4) ;
5. ajoutez et vérifiez de nouveau vos contacts (§ 6) : un envoi signé ne s'ouvre que si son expéditeur est vérifié sur ce
   poste ; donnez-leur votre nouvelle carte, car votre clé a changé pour eux aussi ;
6. rouvrez ce qui vous attend avec votre **ancien** kit, en ligne de commande :

```sh
plisur recevoir --vers <dossier> --kit <fichier de l'ancien kit>
```

Le même kit rouvre aussi une copie chiffrée gardée ailleurs : `plisur ouvrir --depuis <dossier> --vers <dossier> --kit
<fichier de l'ancien kit>`. [tests : `kit_rouvre_sur_un_poste_neuf`, `poste_perdu_dit_dans_le_bon_ordre`]

## 6. Envoyer à votre tour (mode B)

Le client chiffre et signe le fichier sur votre poste, pour un contact que vous avez vérifié :

```sh
plisur contact ajouter <carte du contact>
plisur contact numero <nom>             # à comparer avec lui, de vive voix
plisur contact verifier <nom> <numéro>
plisur envoyer <nom> <fichier> --vers-serveur <son compte>
plisur envois                           # les envois pas encore terminés
plisur reprendre <envoi>
plisur abandonner <envoi>               # l'oublier, s'il ne doit pas repartir
```

Une coupure ne fait pas tout renvoyer : `reprendre` repart de là où l'envoi s'est arrêté, vers le compte du début (un
envoi coupé avant la mise à jour qui note ce compte le demande : `--vers-serveur <son compte>`). Un envoi dont le
fichier a changé ou disparu ne se reprend plus : abandonnez-le et recommencez. Votre fichier n'est jamais touché. [banc : client,
`contacts_verifies`, `envoi_mode_b_par_sftp`, `coupure_puis_reprise`]

Plisur retient le compte de chaque contact après un envoi fini. Un agent IA ne peut pas en choisir un autre ; au premier
envoi, la question qu'il vous pose le dit. Une ligne `AILLEURS` au relevé des accusés veut dire que l'accusé est au nom
d'un autre compte que celui que vous aviez choisi : la remise n'est pas prouvée. [tests :
`compte_retenu_et_autre_compte_refuse_a_l_agent`, `accuse_d_un_autre_compte_ne_prouve_pas_la_remise`]

Une clé n'a qu'un nom dans votre carnet : une carte qui porte la clé d'un contact déjà connu sous un autre nom n'est pas
ajoutée, et un nom qui mêle plusieurs alphabets (un « о » cyrillique dans « Bоb ») est signalé. [test :
`une_cle_un_seul_nom`]

Dans la fenêtre, l'onglet **Envoyés** montre tous les envois du poste, du plus récent au plus ancien : « Coupé » (avec
les morceaux déjà partis ; choisissez-le pour le reprendre ou l'abandonner), « Déposé », ou « Remis » quand les accusés signés le prouvent (§ 7). [tests d'écran :
`envoyes_disent_coupe_depose_ou_remis`]

## 7. Les accusés de réception

L'administrateur vous donne la clé publique du facteur ; avec elle, le client vérifie les accusés signés de vos envois
(remis, à qui, quand) :

```sh
plisur serveur cle-accuses <fichier>
plisur accuses
plisur accuses ranger <jours>           # retire du poste les accusés remis depuis plus de <jours> jours
```

Quand l'administrateur change la clé, il vous donne la nouvelle et le fichier de l'ancienne : passez les deux à
`cle-accuses`. Vos accusés d'avant restent vérifiables ; un accusé plus récent au nom de l'ancienne clé est refusé.
[test : `ancienne_cle_du_facteur_bornee_a_son_dernier_maillon`]

`REMIS` : chaque dépôt de l'envoi, manifeste compris, a son accusé signé. `ATTENTE` : tout est parti, des accusés
manquent encore. `COUPÉ` : une partie seulement est partie ; même si elle est remise, le destinataire ne peut rien
ouvrir tant que l'envoi n'est pas repris (§ 6). `accuses ranger` ne touche pas à un envoi coupé.
[test : `envoi_coupe_jamais_dit_remis_ni_range`]

`accuses ranger` retire aussi, pour ces envois remis, leurs lignes de `depots.txt` et leur état (`envois/`). Dans la
fenêtre : « Ranger les accusés… » (onglet Accusés), avec le nombre de jours.

[banc : client, `accuses_signes_rapproches`, `accuses_ranges_pas_retelecharges`]

**Donner la preuve à un tiers** (un client, un auditeur, un juge) : `plisur accuses exporter <dossier>`, ou « Exporter
les accusés… » dans l'onglet Accusés, écrit un nouveau dossier `accuses_plisur_<date>` : les accusés signés tels que le
serveur les a donnés, la clé publique du facteur, un relevé `releve.csv` (une ligne par accusé : envoi, fichier,
dépôt, empreinte du chiffré, destinataire, heure de remise en UTC, maillon du journal, transport ; s'ouvre dans un
tableur) et un `lisez_moi.txt`. Qui le reçoit le vérifie avec le client Plisur, sans identité ni serveur :

```sh
plisur accuses verifier <dossier de l'export>
```

Chaque accusé est vérifié avec la clé du facteur, et chaque ligne du relevé comparée à son accusé : une heure ou une
empreinte retouchée est refusée. Ce que l'accusé prouve : ce contenu chiffré a été remis à ce compte, à cette heure. Le
nom du fichier, lui, est déclaré par l'expéditeur : le serveur ne le connaît pas. Comparez aussi l'identifiant de la clé avec celui que l'administrateur lit sur le
serveur. [tests : `export_des_accuses_verifiable_par_un_tiers_et_retouche_refusee`]

## 8. En cas de problème

```sh
plisur diagnostic            # l'état du client, sans rien de secret
plisur diagnostic --reseau   # essaie aussi le serveur
```

Vous pouvez donner ce texte à votre administrateur ou au support : il ne contient aucune clé.

**Un envoi refusé ou incomplet.** Après une réception, la fenêtre dit « … fichier(s) ouvert(s) dans …, … refusé(s),
… incomplet(s) », puis une ligne `REFUSÉ` par envoi refusé, avec la raison ; en ligne de commande, ce sont des lignes
`REFUSÉ` et `ATTENTE`. Un envoi refusé n'écrit rien dans votre dossier ; il reste chiffré, tel qu'il est arrivé, sur
votre poste et sur le serveur (seuls les envois ouverts sont effacés du serveur), et il est essayé de nouveau à chaque
réception. Selon la raison :

- « expéditeur inconnu » : ajoutez la carte de l'expéditeur et vérifiez-la, puis recevez de nouveau ;
- « pas chiffré pour vous » : l'envoi vise une autre de vos identités, par exemple celle d'un ancien poste : recevez
  avec votre kit (§ 5, « Poste perdu, ou poste neuf ») ; sinon il ne vous était pas destiné ;
- « signature fausse », « morceau modifié », « différent de ce que le serveur a reçu », « fichier assemblé différent
  de celui annoncé », « destiné à quelqu'un d'autre, puis transmis » : l'envoi a été modifié ou détourné en chemin.
  N'essayez pas de l'ouvrir autrement ; prévenez l'expéditeur par un autre moyen (téléphone) et votre administrateur,
  avec le texte de `plisur diagnostic` ;
- « en-tête age trop long » : l'en-tête du fichier chiffré dépasse 64 Kio ou 256 lignes, ce qu'aucun envoi de Plisur
  ne produit ;
  le fichier n'est pas déchiffré. Prévenez votre administrateur, avec le texte de `plisur diagnostic` ;
- « nom de fichier dangereux », « nom refusé » : le nom donné par l'expéditeur n'est pas sûr sur tous les systèmes ;
  demandez-lui de renommer le fichier et de le renvoyer ;
- `ATTENTE … incomplet` : tous les morceaux ne sont pas encore arrivés ; rien à faire, la prochaine réception le
  rouvre. Si l'expéditeur a renoncé, l'envoi se met de côté comme un refus (ci-dessous), sinon il attend sans fin.

Une ligne `AVIS` dit ce que le serveur a donné de travers (un nom dangereux, une taille fausse, un fichier illisible) :
ce fichier est laissé sur le serveur, les autres arrivent quand même. Si la liaison tombe, ce qui était déjà arrivé
s'ouvre et le reste vient à la réception suivante. [tests : `un_fichier_fautif_n_arrete_pas_la_reception`,
`liaison_coupee_ce_qui_est_arrive_s_ouvre`]

Un refus qui ne se lèvera pas (signature fausse, morceau modifié, envoi qui ne vous est pas destiné) se **met de
côté** : dans la fenêtre, onglet **Reçus**, chaque refus de la dernière réception a un bouton « Mettre de côté » ; en
ligne de commande, `plisur ecarter <ce qui est refusé>`, ce qui suit `REFUSÉ` (l'identifiant de l'envoi, `dépôt …`,
ou le nom d'un de ses fichiers). Ses fichiers, toujours chiffrés, vont dans le sous-dossier `recus/ecartes/` du dossier
du client : rien n'est détruit, c'est une pièce à garder si vous signalez l'envoi. Il n'est plus réessayé ni signalé,
et la réception suivante l'efface du serveur, comme un envoi ouvert (sauf avec `--garder`). Ne mettez pas de côté
un « expéditeur inconnu » que vous attendiez : vérifiez plutôt sa carte, l'envoi s'ouvrira à la réception suivante.

**Connexion lente.** Pendant un envoi, Plisur mesure le débit de chaque morceau déposé. Sous 2 Mbit/s (250 Ko/s),
mesurés pendant au moins deux secondes, il le dit, avec le débit et le temps qu'il reste ; dans la fenêtre, un bandeau
« ⚠ Connexion lente » s'affiche sous la barre d'avancement ; en ligne de commande, une ligne `AVIS` part sur la sortie
d'erreur, et le bilan la répète. L'envoi continue : une coupure n'est pas grave, `plisur reprendre` (ou
« Reprendre cet envoi », onglet **Envoyés**) le finit sans renvoyer ce qui est parti. Le conseil : brancher un câble réseau, ou se rapprocher de la
box Wi-Fi. `plisur diagnostic --reseau` dit aussi le temps d'établissement de la connexion : au-delà de 3 s, il
avertit. Mesures qui ont fixé ces seuils : 20 Mo en 19 s à côté d'une box, en 2 min 33 s à travers trois murs
(constat C19, doc 11).

## 9. Si Plisur s'arrête : ouvrir vos fichiers sans lui

Les fichiers de Plisur sont au format age standard : votre kit de récupération et l'outil `age` de référence
(version 1.3 ou plus récente, qui connaît les clés post-quantiques `AGE-SECRET-KEY-PQ-1…`) suffisent pour les
ouvrir, sans le client ni le serveur. Ce qu'il vous faut :

- votre kit (§ 2), sa ligne `age:` ;
- les fichiers encore chiffrés : ceux qui attendent sur le serveur (`/recus`), avec n'importe quel client SFTP, ou ceux
  que le client a téléchargés sans les ouvrir (dossier `recus/` du dossier de données du client). Ceux que le client a
  déjà ouverts sont dans votre dossier de réception, en clair. Pour le client SFTP, il faut une clé SSH du compte : sous
  Linux et macOS, celle du client Plisur (`cle_ssh`, dans le dossier de données du client : `sftp -i …/cle_ssh`) ; sous
  Windows, elle est protégée par DPAPI et ne sert qu'à Plisur (WinSCP ne la lit pas, essayé le 24/12) : créez une clé
  avec WinSCP (PuTTYgen) ou `ssh-keygen`, et demandez à votre administrateur de l'ajouter à votre compte (guide de
  l'administrateur, « Changer la clé SSH d'un compte »).

```sh
# 1. L'identité du kit dans un fichier, lisible de vous seul (sous Windows : copiez la ligne à la main)
sed -n 's/^age: //p' kit_de_recuperation.txt > identite.txt
chmod 600 identite.txt
# 2. Chaque fichier reçu se déchiffre à part
age -d -i identite.txt -o clair/<nom> <fichier>
```

Ensuite, la première ligne de chaque fichier déchiffré dit ce qu'il est (les noms des fichiers ne le disent pas
toujours : sur le serveur, tout s'appelle `<id>.age` et `<id>.manifeste.age`) :

- `plisur-manifeste v1` : le manifeste que le serveur a écrit pour le dépôt `<id>.age` du même `<id>` (lignes `mode:`,
  `nom:`, `taille:`, `sha256:`). En mode A, ce dépôt déchiffré est le fichier lui-même : comparez son SHA-256 à la
  ligne `sha256:`.
- `plisur-morceau v1` : un morceau d'un envoi du mode B. Un en-tête de six lignes (`plisur-morceau v1`, `envoi:`,
  `numero:`, `total:`, `taille:`, une ligne vide), puis les données.
- `plisur-envoi v1` : le manifeste de cet envoi (lignes `envoi:`, `nom:`, `sha256:`, `morceaux:`).

Pour un envoi du mode B, remettez les données de ses morceaux dans l'ordre des numéros, puis comparez le SHA-256 du
tout à la ligne `sha256:` de son manifeste. Après une coupure, un morceau peut être arrivé deux fois : une seule copie
compte (le script prend la première) :

```sh
e=<identifiant de l'envoi>   # la ligne « envoi: » de son manifeste
for f in clair/*; do [ "$(head -n 2 "$f")" = "$(printf 'plisur-envoi v1\nenvoi: %s' "$e")" ] && m=$f; done
: > fichier
for n in $(seq 1 "$(sed -n 's/^morceaux: //p' "$m")"); do
  for f in clair/*; do
    if [ "$(head -n 3 "$f")" = "$(printf 'plisur-morceau v1\nenvoi: %s\nnumero: %s' "$e" "$n")" ]; then
      tail -n +7 "$f" >> fichier; break
    fi
  done
done
sha256sum fichier; sed -n 's/^sha256: //p' "$m"
```

**Sous Windows**, sans `sed` ni `tail` : installez `age` (`winget install --id FiloSottile.age`), mettez les fichiers
chiffrés dans un dossier `recus`, puis dans PowerShell, depuis le dossier qui contient aussi le kit :

```powershell
(Select-String -Path kit_de_recuperation.txt -Pattern '^age: ').Line.Substring(5) | Set-Content -Encoding ascii identite.txt
New-Item -ItemType Directory clair | Out-Null
Get-ChildItem recus -File | ForEach-Object { age -d -i identite.txt -o "clair\$($_.Name)" $_.FullName }
$envoi = '<identifiant de l''envoi>'   # la ligne « envoi: » de son manifeste
$morceaux = @{}; $m = $null
foreach ($f in Get-ChildItem clair -File) {
  $flux = [IO.File]::OpenRead($f.FullName); $t = New-Object byte[] 512; $lu = $flux.Read($t, 0, 512); $flux.Close()
  $l = [Text.Encoding]::ASCII.GetString($t, 0, $lu) -split "`n"
  if ($l[0] -eq 'plisur-envoi v1' -and $l[1] -eq "envoi: $envoi") { $m = $f.FullName }
  if ($l[0] -eq 'plisur-morceau v1' -and $l[1] -eq "envoi: $envoi") {
    $debut = ($l[0..5] | ForEach-Object { $_.Length + 1 } | Measure-Object -Sum).Sum
    $morceaux[[int]($l[2] -replace '^numero: ', '')] = @($f.FullName, $debut)
  }
}
$sortie = [IO.File]::Create((Join-Path $PWD 'fichier'))
foreach ($n in 1..[int]((Select-String -Path $m -Pattern '^morceaux: ').Line -replace '^morceaux: ', '')) {
  $flux = [IO.File]::OpenRead($morceaux[$n][0]); [void]$flux.Seek($morceaux[$n][1], 'Begin'); $flux.CopyTo($sortie); $flux.Close()
}
$sortie.Close()
(Get-FileHash fichier -Algorithm SHA256).Hash.ToLower()
(Select-String -Path $m -Pattern '^sha256: ').Line -replace '^sha256: ', ''
```

Effacez ensuite `identite.txt` : c'est votre clé de récupération en clair.

Ce qu'on perd sans Plisur : la signature du manifeste (Ed25519 et ML-DSA-65) n'est pas vérifiée. L'empreinte prouve
que le fichier est celui que décrit le manifeste, pas qui l'a envoyé. [essayé le 24/12 : un envoi de 10 Mo en deux
morceaux, fait par le client dans un dossier (`--vers-dossier`), ouvert avec age 1.4.0 et la ligne `age:` du kit puis
remis en ordre par le script ci-dessus : empreinte identique à celle du manifeste et à l'original ; la clé publique du
kit relue par `age-keygen -y` est celle de la carte (ligne `recuperation:`) ; le même envoi sous Windows 11, avec
age 1.4.0 pour Windows et le script PowerShell ci-dessus (Windows PowerShell 5.1) : identique. Puis, le 24/12, de bout
en bout dans Windows Sandbox contre un vrai serveur Plisur : un envoi du client Plisur (mode B) et quatre dépôts
WinSCP (mode A), pris dans `/recus` par WinSCP avec une clé ajoutée par l'administrateur, ouverts avec age et ce
script : tous identiques à l'original (`installeur/windows/sandbox/`, 16 vérifications sur 16)]

