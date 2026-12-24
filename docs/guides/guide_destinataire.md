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

1. imprimez-le (ou recopiez-le à la main) et rangez-le à part, loin de ce poste ;
2. vérifiez votre copie : `plisur kit verifier <fichier>` ;
3. effacez ensuite le fichier du poste.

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

Un fichier effacé du serveur ne laisse sur le poste qu'un repère vide (pour ne pas le retélécharger) : sa copie chiffrée
ne prend plus de place. `plisur diagnostic` dit la place prise par le client. [banc : client,
`copies_videes_apres_effacement`]

**Depuis un dossier** (une clé USB, un partage) : `plisur ouvrir --depuis <dossier> --vers <dossier>` vérifie et ouvre
de la même façon, et l'écran **Reçus** le montre aussi. [banc : client, `ouvrir_depuis_un_dossier_note_l_historique`]

**Poste perdu, ou poste neuf** : installez le client, créez une nouvelle identité, puis rouvrez ce qui vous attend
avec votre kit :

```sh
plisur recevoir --vers <dossier> --kit <fichier du kit>
```

Remettez ensuite vos nouvelles clés à l'administrateur (§ 3).

## 6. Envoyer à votre tour (mode B)

Le client chiffre et signe le fichier sur votre poste, pour un contact que vous avez vérifié :

```sh
plisur contact ajouter <carte du contact>
plisur contact numero <nom>             # à comparer avec lui, de vive voix
plisur contact verifier <nom> <numéro>
plisur envoyer <nom> <fichier> --vers-serveur <son compte>
plisur envois                           # les envois pas encore terminés
plisur reprendre <envoi> --vers-serveur <son compte>
```

Une coupure ne fait pas tout renvoyer : `reprendre` repart de là où l'envoi s'est arrêté. [banc : client,
`contacts_verifies`, `envoi_mode_b_par_sftp`, `coupure_puis_reprise`]

Dans la fenêtre, l'onglet **Envoyés** montre tous les envois du poste, du plus récent au plus ancien : « Coupé » (avec
les morceaux déjà partis), « Déposé », ou « Remis » quand les accusés signés le prouvent (§ 7). [tests d'écran :
`envoyes_disent_coupe_depose_ou_remis`]

## 7. Les accusés de réception

L'administrateur vous donne la clé publique du facteur ; avec elle, le client vérifie les accusés signés de vos envois
(remis, à qui, quand) :

```sh
plisur serveur cle-accuses <fichier>
plisur accuses
plisur accuses ranger <jours>           # retire du poste les accusés remis depuis plus de <jours> jours
```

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
empreinte retouchée est refusée. Comparez aussi l'identifiant de la clé avec celui que l'administrateur lit sur le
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
  rouvre.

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
d'erreur, et le bilan la répète. L'envoi continue : une coupure n'est pas grave, `plisur reprendre` (ou « Reprendre
l'envoi coupé ») le finit sans renvoyer ce qui est parti. Le conseil : brancher un câble réseau, ou se rapprocher de la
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

