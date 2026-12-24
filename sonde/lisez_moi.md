# Sonde externe

Ce que le serveur dit de lui-même ne suffit pas : un serveur détourné peut mentir sur son propre état (doc 10 § 5).
La sonde regarde le serveur **de l'extérieur**, chaque heure, depuis une autre machine (une petite machine, ou un
poste du cabinet) :

1. **Ce que le serveur annonce à tous** (`plisur serveur audit`) : sa version d'OpenSSH et les algorithmes de son
   premier message, comparés à ce que `plisur-admin ssh installer` règle : échanges de clés post-quantiques seulement,
   échange « strict » contre Terrapin, clé d'hôte Ed25519, chiffrements authentifiés. Une configuration qui dérive
   (paquet mis à jour, fichier retouché à la main) s'y voit d'abord.
2. **Un aller-retour complet** : un témoin chiffré pour une identité qui n'existe que sur la sonde, déposé, remis par
   le facteur, reçu, signature vérifiée, identique, avec son accusé signé. La clé d'hôte épinglée est vérifiée au
   passage : un serveur remplacé arrête tout.

Une alerte, c'est une ligne `ALERTE`, un message au journal système (`logger`, priorité `crit`) et le code de
sortie 2. Essayé par le banc (`banc/essais/essai_sonde.sh`) : aller-retour, puis trois pannes provoquées (un échange de
clés classique ajouté à la main, le facteur arrêté, la clé d'hôte changée), chacune dite.

## Mise en place (une fois)

Sur la machine de la sonde, avec le client `plisur` :

```sh
plisur --dossier ~/.local/share/plisur-sonde/envoi identite creer --nom "sonde envoi"
plisur --dossier ~/.local/share/plisur-sonde/reception identite creer --nom "sonde reception"
plisur --dossier ~/.local/share/plisur-sonde/envoi identite cle-ssh       # à donner à l'administrateur
plisur --dossier ~/.local/share/plisur-sonde/reception identite cle-ssh   # idem
plisur --dossier ~/.local/share/plisur-sonde/reception identite carte > reception.carte
plisur --dossier ~/.local/share/plisur-sonde/envoi identite carte > envoi.carte
```

Sur le serveur, l'administrateur crée les deux comptes et leur relation (`sonde_e` dépose, `sonde_r` reçoit ; les
clés de réception sont les lignes `age:` et `recuperation:` de `reception.carte`) :

```sh
plisur-admin compte creer sonde_r --cle-ssh r.pub --reception --destinataires r_age.pub
plisur-admin compte creer sonde_e --cle-ssh e.pub --plisur
plisur-admin relation ajouter sonde_e sonde_r
```

Puis, sur la sonde : chaque identité a la carte de l'autre en contact vérifié (la réception n'ouvre que ce que signe
un contact vérifié), le serveur et son empreinte (donnée par l'administrateur), la clé publique du facteur pour
vérifier les accusés.

```sh
# Les deux identités sont sur la sonde : le numéro se compare ici, sans appel.
plisur --dossier …/envoi contact ajouter reception.carte
plisur --dossier …/envoi contact verifier "sonde reception" \
    "$(plisur --dossier …/envoi contact numero "sonde reception" | tr -cd 0-9)"
plisur --dossier …/reception contact ajouter envoi.carte
plisur --dossier …/reception contact verifier "sonde envoi" \
    "$(plisur --dossier …/reception contact numero "sonde envoi" | tr -cd 0-9)"
plisur --dossier …/envoi serveur choisir <hôte> 22 sonde_e <empreinte SHA256:…>
plisur --dossier …/reception serveur choisir <hôte> 22 sonde_r <empreinte SHA256:…>
plisur --dossier …/envoi serveur cle-accuses cle_accuses.pub
```

## Chaque heure

```sh
install -m 0755 plisur-sonde.sh ~/.local/bin/plisur-sonde
install -m 0644 plisur-sonde.service plisur-sonde.timer ~/.config/systemd/user/
cat > ~/.config/plisur-sonde.conf <<'FIN'
SONDE_ENVOI=/home/<vous>/.local/share/plisur-sonde/envoi
SONDE_RECEPTION=/home/<vous>/.local/share/plisur-sonde/reception
SONDE_COMPTE=sonde_r
SONDE_DELAI=900
FIN
systemctl --user enable --now plisur-sonde.timer
loginctl enable-linger "$USER"     # pour qu'elle tourne sans session ouverte
```

Une alerte met le service en échec (`systemctl --user status plisur-sonde`) ; pour être prévenu autrement (courriel,
messagerie), ajouter un `OnFailure=` au service.

Sous macOS, le script tourne tel quel (lancé par `launchd`). Sous Windows, les mêmes commandes du client
(`serveur audit`, `envoyer`, `recevoir`, `accuses`) se lancent depuis le Planificateur de tâches.

La sonde ne garde qu'une semaine d'accusés de ses témoins (`plisur accuses ranger 7`).
