# Guide du destinataire : recevoir des fichiers avec Plisur

Pour la personne (ou le service) qui reçoit des fichiers déposés par des partenaires sur un serveur Plisur : un
cabinet, une comptabilité, un service achats. Vous installez le client Plisur sur votre poste ; c'est là, et nulle part
ailleurs, que vos fichiers redeviennent lisibles.

Le parcours Windows de ce guide (§ 1 à 5) a été suivi sur un Windows 11 neuf le 23/12, avec un vrai serveur en conteneur.
Le reste (envoyer, export des accusés, ouvrir sans Plisur) ne l'a pas encore été d'un bout à l'autre. Ses commandes sont essayées par le banc du
client (`banc/essais/essai_client_plisur.sh`, 17 vérifications) et, sous Windows, par le parcours des guides dans
Windows Sandbox (identité, carte, clé SSH, kit, réception d'un fichier déposé avec WinSCP). [banc : client, 17 vérifications sur 17 ;
essai : Windows 11 neuf, parcours des guides]

> **Statut** : avant tout audit. Rien n'est encore prêt pour protéger de vrais documents : il manque l'audit externe et un
> pilote (README, « Ce qui est prévu »).

## 1. Installer

- **Windows 11** : l'installeur `Plisur-<version>-x64.msi` s'installe pour votre seul compte, sans droits
  d'administrateur. Il n'a pas encore de signature reconnue par Windows : le navigateur peut le retenir et
  demander s'il faut le conserver, et SmartScreen avertir à l'ouverture ([doc 18](../18_parcours_de_bout_en_bout.md) § 5).
  Conservez-le, puis comparez son empreinte à celle de `SHA256SUMS` **avant** de l'ouvrir ; si elle diffère, supprimez-le.
  Une fois l'installation finie, Plisur s'ouvre ; ensuite, son icône est sur le bureau et dans le menu Démarrer.
  Sont installés `plisur-interface` (la fenêtre) et `plisur` (la ligne de commande, ajoutée au `PATH` de votre compte),
  avec `plisur-agent` et `plisur-mcp` pour qui automatise. Tout ce qui va jusqu'à votre premier fichier (§ 2 à 5) se
  fait dans la fenêtre ; ce guide donne ensuite la même chose au terminal.
- **Linux** : les programmes `plisur` et `plisur-interface` des versions publiées (compilés pour glibc 2.28 et plus).
  Les boutons « Choisir… » ouvrent la fenêtre du bureau (`xdg-desktop-portal`, présent avec GNOME et KDE, sinon `zenity`) ;
  sans elle, Plisur le dit, et les fichiers se glissent sur la fenêtre.
- **macOS** : le client se compile et passe ses tests sur un vrai Mac (celui de l'intégration continue), mais personne
  dans le projet ne l'a encore essayé à la main ([#18](../../../../issues/18)). Aucun paquet : `cargo build --release -p
  plisur_client -p plisur_interface` depuis le code.
- **Où** : la page « Télécharger » du site, ou les [versions du dépôt](../../../../releases). Le client se construit aussi
  depuis le code, avec les prérequis de [CONTRIBUTING](../../CONTRIBUTING.md).

Ce guide décrit la 0.9.1. Ses images sont dessinées par Plisur lui-même (`rendu_ecrans`), sur des données d'exemple.

Le client range ses données dans le dossier de données de votre compte ; `--dossier <d>` ou la variable
`PLISUR_DOSSIER` en choisit un autre.

## 2. Créer votre identité et garder votre kit

Au premier lancement, la fenêtre vous guide en deux étapes : votre nom, puis la copie de votre kit. Aucun serveur n'est
demandé. « Plus tard » remet la seconde au prochain lancement. [test d'écran : `mise_en_route_guidee_au_clavier` ; essai :
Windows neuf, `installeur/windows/sandbox/essayer.ps1 -Parcours`]

<img src="images/mise_en_route.png" width="720" alt="La fenêtre au premier lancement : « Bienvenue. Quel est votre nom ? », un champ et le bouton « Créer mon identité ».">

1. **Votre identité** : tapez votre nom, puis « Créer mon identité ». Elle naît sur ce poste : une clé de réception `age`
   post-quantique et une clé de signature (Ed25519 et ML-DSA-65). Sous Windows, ces clés sont protégées par DPAPI. Rien
   n'est créé sur le serveur. Un **kit de récupération** naît avec elle.
2. **La copie du kit** : branchez une clé USB, « Choisir ma clé USB… » : Plisur y écrit la copie, la relit et la vérifie.
   Dans un dossier de ce même poste, elle n'est pas une sauvegarde : Plisur le dit, et attend que vous la mettiez
   ailleurs (ou l'imprimiez) puis « Vérifier ce kit ».
3. Rangez-la loin de ce poste : elle est en clair, qui la lit peut ouvrir vos fichiers. Puis « Effacer le kit d'ici »,
   possible une fois une copie vérifiée.

<img src="images/cle_et_recuperation.png" width="720" alt="La page « Clé et récupération » : l'avis « Le kit est encore sur ce poste », le bouton « Choisir ma clé USB », puis le nom, l'empreinte et la protection de la clé.">

Au terminal :

```sh
plisur identite creer --nom cabinet
plisur kit enregistrer <dossier>
plisur kit verifier <fichier de la copie>
plisur kit effacer
```

Sur le poste, le kit est protégé comme vos clés (DPAPI sous Windows ; fichier réservé à votre compte ailleurs). Celui
qu'une version d'avant avait laissé en clair est protégé à la première ouverture. [tests :
`copie_lisible_ailleurs_puis_original_efface`, `kit_copie_verifie_puis_efface_de_l_ecran`]

Vérifiez bien la copie, pas le fichier d'origine : le client note la date de la dernière copie vérifiée, et
`plisur diagnostic` comme l'accueil avertissent tant qu'il n'y en a aucune. Après une mise à jour,
cet avis paraît une fois pour les identités plus anciennes : vérifiez votre copie, il disparaît.

C'est le seul moyen de rouvrir vos fichiers si ce poste est perdu. [banc : client, `kit_de_recuperation`]

L'accueil propose ensuite deux usages : **Mon coffre** (§ 2 bis), sans serveur, et **Échanger** (§ 3 à 7), avec celui de
votre organisation.

<img src="images/accueil.png" width="720" alt="L'accueil de Plisur : deux grandes cartes, « Mon coffre » et « Échanger », et l'état du kit de récupération.">

## 2 bis. Garder des fichiers pour vous : Mon coffre

Aucun serveur, aucun réseau. Glissez des fichiers ou des dossiers sur la fenêtre, collez-les (Ctrl+V), ou « Choisir des
fichiers… » : une copie chiffrée entre au coffre. Elle est relue depuis le disque et comparée à l'original avant d'être annoncée ; l'original n'est jamais touché, et
reste en clair là où il est : à vous de décider s'il y reste. [tests : `ranger_lister_ouvrir_retirer`,
`de_l_installation_au_premier_fichier_sans_terminal`]

<img src="images/coffre.png" width="720" alt="Mon coffre : le cadre où glisser un fichier, la liste des fichiers rangés avec leur date et leur taille, et les boutons « Ouvrir », « Enregistrer une copie dans… » et « Retirer du coffre… ».">

Il se tient comme l'explorateur de fichiers de votre ordinateur :

| Pour | À la souris | Au clavier |
|---|---|---|
| choisir plusieurs fichiers | Ctrl+clic, Maj+clic | Maj+flèches, Ctrl+A |
| voir toutes les actions | clic droit | touche Menu, ou Maj+F10 |
| ouvrir un fichier, entrer dans un dossier | double-clic | Entrée |
| remonter d'un dossier | « ↑ », ou son nom en haut | Retour arrière |
| copier, couper, coller | clic droit | Ctrl+C, Ctrl+X, Ctrl+V |
| ranger dans un dossier | glisser dessus | Ctrl+X, puis Ctrl+V dans le dossier |
| renommer, retirer | clic droit | F2, Suppr |

- **Les dossiers** se créent (« Nouveau dossier ») ou s'importent entiers, avec leurs sous-dossiers. Leurs noms, et ceux que
  vous donnez aux fichiers, sont chiffrés eux aussi. Le même fichier n'entre pas deux fois au même endroit ; un autre du même
  nom entre sous « nom (2) ». [tests : `dossiers_importer_deplacer_renommer_sortir`, `mon_coffre_comme_un_explorateur`]
- **Copier vers votre ordinateur** : Copier, puis Coller dans l'Explorateur. Plisur prépare pour cela des copies **en clair** ;
  une fois collées, « Effacer ces copies ». Glisser du coffre vers l'Explorateur n'est pas possible.
- **Aperçu du texte** (clic droit) montre un fichier texte, à sélectionner et à copier, sans rien écrire en clair sur le
  disque. [test : `apercu_du_texte_sans_rien_ecrire`]
- **Ouvrir** écrit une copie **en clair** sur ce poste et l'ouvre. Modifiée, elle ne remplace pas celle du coffre :
  rangez-la de nouveau. « Effacer ces copies » retire celles qui n'ont pas changé, jamais une copie modifiée. Un fichier
  qui peut lancer un programme est seulement montré dans son dossier. [test : `une_copie_modifiee_n_est_jamais_effacee`]
- **Retirer du coffre…** efface pour de bon, après confirmation.
- **Où il est** : `Documents/Plisur - coffre`. « Changer… » en choisit un autre, ou ouvre un coffre qui existe déjà.
- **Le sauvegarder** : copiez ce dossier ailleurs. Il ne montre que le nombre de fichiers, leur taille et leurs dates, ni
  les noms ni le contenu. Ne rangez pas la copie du kit au même endroit.
- **Ordinateur perdu** : installez Plisur sur un autre, créez une identité, puis Mon coffre, « Reprendre un ancien
  coffre… » : la sauvegarde du dossier et l'ancien kit. [test : `poste_perdu_le_kit_reprend_le_coffre_ailleurs`]

Ce que le coffre ne fait pas : il ne protège pas d'un logiciel malveillant dans votre session ouverte, qui peut lire ce que
vous ouvrez ; et sans votre identité ni une copie du kit, personne ne peut le rouvrir. Si le fichier où il garde ses dossiers
est abîmé, aucun de vos fichiers n'est perdu : ils se montrent tous ensemble, sous leur nom d'origine.
[test : `rangement_abime_rien_n_est_perdu`]

## 3. Ce que vous remettez à l'administrateur

Deux fichiers, qui ne contiennent que des clés publiques : vos deux clés de réception (celle de votre identité et
celle de votre kit) et votre clé SSH, créée sur le poste à ce moment-là.

Dans la fenêtre, **Échanger**, onglet **Serveur** : choisissez un dossier, puis « Enregistrer mes clés ». Vous y trouvez
`<votre nom>_age.pub` et `<votre nom>_ssh.pub` ; un fichier du même nom n'est jamais remplacé. Au terminal :

```sh
plisur identite exporter <dossier>
```

Rien n'y est secret, mais remettez-les vous-même : l'administrateur doit être sûr qu'elles viennent de vous. Qui les
remplacerait par les siennes recevrait vos fichiers. [tests : `deux_fichiers_de_cles_publiques_sans_rien_ecraser`,
`cles_pour_l_administrateur_enregistrees_de_la_fenetre`]

L'administrateur crée votre compte avec ces deux fichiers ([guide de l'administrateur](guide_administrateur.md) § 6).
Si vous voulez aussi **envoyer** des fichiers chiffrés depuis votre poste (§ 6), dites-le-lui : votre compte doit être
créé avec `--plisur`.

## 4. Choisir votre serveur

L'administrateur vous donne l'adresse, le port, votre nom de compte et l'**empreinte** de la clé du serveur
(`SHA256:…`), par un autre chemin que le courriel qui annonce le serveur (de vive voix, au téléphone, sur papier).

**Il vous a remis un fichier de connexion ?** Dans Échanger, « J'ai un fichier de connexion… », ou glissez-le sur la fenêtre :
tout se remplit. Comparez l'empreinte affichée avec celle qu'il vous dit de vive voix, puis « Enregistrer ce serveur ». Au
terminal : `plisur serveur importer <fichier> <empreinte SHA256:…>`, qui refuse si elles diffèrent.
[test : `fichier_de_connexion_glisse_sur_la_fenetre` ; banc : client, `fichier_de_connexion`]

Sinon, dans la fenêtre, onglet **Serveur** : remplissez les quatre champs, puis « Essayer la connexion » (rien n'est enregistré)
et « Enregistrer ce serveur ». L'essai dit si l'empreinte est la bonne et si votre compte accepte votre clé ; tant que
l'administrateur n'a pas enregistré vos clés (§ 3), il le dit aussi. Au terminal :

```sh
plisur serveur choisir sftp.example.fr 22 cabinet SHA256:…
plisur serveur voir
plisur diagnostic --reseau
```

<img src="images/serveur.png" width="720" alt="L'onglet « Serveur » : « Enregistrer mes clés » pour l'administrateur, puis l'adresse, le port, le compte et l'empreinte du serveur, « Essayer la connexion » et « Enregistrer ce serveur » (valeurs d'exemple).">

Le client n'accepte jamais une clé de serveur « à la première vue » : une empreinte fausse est refusée, avant toute
authentification. Le message montre alors l'empreinte que ce serveur présente : ne la recopiez pas, demandez la bonne à
l'administrateur. [banc : client, `empreinte_fausse_refusee` ; tests : `serveur_choisi_de_la_fenetre`,
`de_l_installation_au_premier_fichier_sans_terminal`]

## 5. Recevoir et ouvrir

Dans la fenêtre, onglet **Reçus** : « Relever maintenant ». Le client télécharge ce qui vous attend sur le serveur, le
vérifie, l'ouvre dans `Documents/Plisur - reçus`, puis l'efface sur le serveur. Au terminal, vous choisissez le dossier :

```sh
plisur recevoir --vers <dossier>
```

Avec `--garder`, il laisse les fichiers sur le serveur. Une seconde réception ne crée pas de doublon.
[banc : client, `recevoir_verifie_ouvre_et_efface`, `seconde_reception_sans_doublon`]

L'onglet **Reçus** montre un tableau (fichier, expéditeur, heure de réception à l'heure de votre poste, état) : un
fichier est « Nouveau » tant que vous ne l'avez pas ouvert, affiché ou enregistré depuis la fenêtre, puis « Ouvert » ;
l'onglet compte les nouveaux (après la mise à jour qui apporte cet état, les fichiers reçus avant elle sont tous
« Nouveau » : Plisur ne sait pas lesquels vous aviez déjà ouverts). Pour le fichier choisi : **Ouvrir le fichier** (avec son programme habituel),
**Afficher dans le dossier**, **Enregistrer déchiffré dans…** (une copie dans le dossier de votre choix, sans rien
écraser, avec la même marque « venu d'Internet » sous Windows). Un fichier qui peut lancer un programme (`.exe`,
`.msi`, `.lnk`, `.ps1`, `.js`… la liste d'Outlook) ne s'ouvre pas d'un clic : vérifiez d'abord auprès de l'expéditeur
qu'il vous l'a bien envoyé. [tests d'écran : `recus_en_tableau_nouveau_ou_ouvert_et_compte_des_nouveaux`,
`recu_choisi_s_ouvre_s_affiche_ou_s_enregistre_ailleurs`, `copie_ouverture_et_kit_sur_le_poste`]

La page **Clé et récupération** (depuis l'accueil) dit comment vos clés sont protégées sur ce poste, vous avertit tant que le fichier du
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
6. rouvrez ce qui vous attend avec votre **ancien** kit : onglet **Reçus**, « Relever avec un kit… », le fichier du kit,
   puis « Relever ». Plisur n'en garde pas de copie. Au terminal :

```sh
plisur recevoir --vers <dossier> --kit <fichier de l'ancien kit>
```

Le même kit rouvre aussi une copie chiffrée gardée ailleurs : `plisur ouvrir --depuis <dossier> --vers <dossier> --kit
<fichier de l'ancien kit>`. [tests : `kit_rouvre_sur_un_poste_neuf`, `poste_perdu_dit_dans_le_bon_ordre`,
`de_l_installation_au_premier_fichier_sans_terminal`]

## 6. Envoyer à votre tour (mode B)

Le client chiffre et signe le fichier sur votre poste, pour un contact que vous avez vérifié.

Dans la fenêtre, onglet **Contacts** : ajoutez la carte qu'il vous a remise, choisissez son nom, comparez le numéro de
sécurité avec lui de vive voix, tapez celui qu'il vous lit, puis « Marquer vérifié ». Ensuite, onglet **Envoyer** : le
contact, son compte sur le serveur, le fichier, « Envoyer ».

<img src="images/contacts.png" width="720" alt="L'onglet « Contacts » : à gauche, un contact vérifié et un contact à vérifier ; à droite, le numéro de sécurité à comparer, le champ « numéro qu'il vous lit » et le bouton « Marquer vérifié ».">

Au terminal :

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
(remis, à qui, quand). Dans la fenêtre : onglet **Serveur**, « Clé des accusés », le fichier (tapé ou glissé), « Ajouter
la clé » ; comparez de vive voix l'identifiant affiché avec celui de l'administrateur. Puis onglet **Accusés**,
« Relever les accusés ». [test d'écran : `cle_des_accuses_ajoutee_de_la_fenetre`] Au terminal :

```sh
plisur serveur cle-accuses <fichier>
plisur accuses
plisur accuses ranger <jours>           # retire du poste les accusés remis depuis plus de <jours> jours
```

Quand l'administrateur change la clé, il vous donne la nouvelle et le fichier de l'ancienne : ajoutez les deux, de
la même façon. Vos accusés d'avant restent vérifiables ; un accusé plus récent au nom de l'ancienne clé est refusé.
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

