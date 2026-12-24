#!/bin/sh
# Réseau réel simulé (doc 18 § 4) : un poste derrière un routeur qui traduit les adresses comme une box (NAT,
# masquerade nftables), sur un lien à MTU 1280 (tunnel, réseau mobile, minimum d'IPv6), et un routeur qui oublie une
# connexion restée muette plus de 30 s puis jette ses paquets (comme les box les plus pressées : nf_conntrack_tcp_loose=0,
# paquets « invalid » jetés). Trois espaces réseau dans le conteneur :
# « poste » (192.168.1.2, MTU 1280), le conteneur lui-même en routeur (192.168.1.1 et 10.20.0.1), « serveur »
# (10.20.0.2), où tourne OpenSSH réglé par plisur-admin. Prérequis : NET_ADMIN et SYS_ADMIN (espaces réseau),
# net.ipv4.ip_forward=1, nf_conntrack_tcp_timeout_established=30 et nf_conntrack_tcp_loose=0 (cargo xtask banc) ; plisur-admin,
# plisur-sftp, plisur-facteur, plisur et age_essai dans /b. Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }
# Espaces réseau sans « ip netns » : il monte /run/netns, ce que le profil AppArmor des conteneurs refuse (Ubuntu,
# intégration continue) ; un processus qui dort dans un espace neuf suffit, et nsenter y lance les commandes.
espace() { unshare --net sleep 100000 > /dev/null 2>&1 & echo $!; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
install -m 0755 /b/plisur /usr/local/bin/plisur
T=$(mktemp -d)
chmod 0755 "$T"

# 1. Le réseau : poste -- (MTU 1280) -- routeur NAT -- serveur.
POSTE=$(espace)
SERVEUR=$(espace)
sleep 0.5
poste() { nsenter --net="/proc/$POSTE/ns/net" "$@"; }
serveur() { nsenter --net="/proc/$SERVEUR/ns/net" "$@"; }
ip link add p0 type veth peer name r0
ip link add s0 type veth peer name r1
ip link set p0 netns "$POSTE"
ip link set s0 netns "$SERVEUR"
ip addr add 192.168.1.1/24 dev r0 && ip link set r0 mtu 1280 up
ip addr add 10.20.0.1/24 dev r1 && ip link set r1 up
poste ip link set lo up && poste ip addr add 192.168.1.2/24 dev p0 && poste ip link set p0 mtu 1280 up
poste ip route add default via 192.168.1.1
serveur ip link set lo up && serveur ip addr add 10.20.0.2/24 dev s0 && serveur ip link set s0 up
serveur ip route add default via 10.20.0.1
nft add table ip nat && nft 'add chain ip nat apres { type nat hook postrouting priority 100 ; }' \
    && nft add rule ip nat apres oifname r1 masquerade \
    && nft add table ip filtre && nft 'add chain ip filtre transit { type filter hook forward priority 0 ; }' \
    && nft add rule ip filtre transit ct state invalid drop
r=$?
poste ping -c 2 -W 2 10.20.0.2 > "$T/ping.out" 2>&1
p=$?
attente=$(cat /proc/sys/net/netfilter/nf_conntrack_tcp_timeout_established 2> /dev/null)
[ "$r" = 0 ] && [ "$p" = 0 ] && [ "$(cat /proc/sys/net/ipv4/ip_forward)" = 1 ] && [ "$attente" = 30 ] \
    && [ "$(cat /proc/sys/net/netfilter/nf_conntrack_tcp_loose 2> /dev/null)" = 0 ]
verif reseau_nat_en_place $? "nft $r, ping $p, oubli du NAT après ${attente:-?} s de silence"

# 2. La MTU de 1280 est bien en vigueur : 1252 octets de données ICMP passent sans fragmenter, 1253 non.
poste ping -c 1 -W 2 -M do -s 1252 10.20.0.2 > /dev/null 2>&1
a=$?
poste ping -c 1 -W 2 -M do -s 1253 10.20.0.2 > /dev/null 2>&1
b=$?
[ "$a" = 0 ] && [ "$b" != 0 ]
verif mtu_1280_en_vigueur $? "1280 passe, 1281 refusé sans fragmenter"

# Comptes, puis OpenSSH réglé par plisur-admin, dans l'espace du serveur.
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" facteur preparer > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
serveur /usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
O="$O -o ConnectTimeout=30"
remettre_et_comparer() {
    en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
    n=0
    for id in $(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out"); do
        /b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$id.age" | cmp -s - "$1" || return 99
        n=$((n + 1))
    done
    echo "$n"
}

# 3. Un dépôt de 8 Mo par OpenSSH, à travers le NAT et la MTU de 1280 : remis et identique.
head -c 8000000 /dev/urandom > "$T/gros.bin"
printf 'put %s /envoyer/cabinet/par_le_nat.bin\nbye\n' "$T/gros.bin" > "$T/lot1"
debut=$(date +%s)
# shellcheck disable=SC2086
poste sftp -b "$T/lot1" -i "$T/dupont" $O dupont@10.20.0.2 > "$T/sftp1.out" 2>&1
r=$?
duree=$(($(date +%s) - debut))
n=$(remettre_et_comparer "$T/gros.bin")
[ "$r" = 0 ] && [ "$n" = 1 ]
verif depot_par_le_nat_et_mtu_1280 $? "8 Mo en $duree s, remis et identique"
[ "$r" = 0 ] || tail -n 3 "$T/sftp1.out" | sed 's/^/  /'

# 4. Le serveur voit l'adresse du routeur, jamais celle du poste (c'est ce que voit un vrai serveur).
grep -q 'Accepted publickey for dupont from 10.20.0.1 ' "$T/sshd.log" && ! grep -q '192.168.1.2' "$T/sshd.log"
verif serveur_voit_l_adresse_du_routeur $? "$(grep -o 'Accepted publickey for dupont from [0-9.]*' "$T/sshd.log" | head -n 1)"

# 5. Une session muette 45 s, plus longtemps que le routeur ne garde la connexion sans trafic : les messages de
#    maintien du serveur (ClientAliveInterval) la gardent ouverte, le dépôt qui suit passe. Le client n'envoie ici
#    aucun maintien de son côté.
head -c 300000 /dev/urandom > "$T/apres_pause.bin"
printf '!sleep 45\nput %s /envoyer/cabinet/apres_pause.bin\nbye\n' "$T/apres_pause.bin" > "$T/lot2"
# shellcheck disable=SC2086
poste sftp -b "$T/lot2" -i "$T/dupont" $O -o ServerAliveInterval=0 dupont@10.20.0.2 > "$T/sftp2.out" 2>&1
r=$?
n=$(remettre_et_comparer "$T/apres_pause.bin")
[ "$r" = 0 ] && [ "$n" = 1 ]
verif pause_plus_longue_que_le_nat $? "45 s de silence côté client, oubli du NAT à 30 s : sftp $r, $n remis et identique"
[ "$r" = 0 ] || tail -n 3 "$T/sftp2.out" | sed 's/^/  /'

# 6. Le client Plisur (mode B, russh), depuis le poste derrière le NAT et la MTU de 1280 : envoi, remise, réception.
P="$T/postes"
for n in martin bureau; do plisur --dossier "$P/$n" identite creer --nom "$n" > /dev/null; done
plisur --dossier "$P/martin" identite cle-ssh > "$T/martin_ssh.pub"
plisur --dossier "$P/bureau" identite cle-ssh > "$T/bureau_ssh.pub"
plisur --dossier "$P/bureau" identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > "$T/bureau_age.pub"
"$A" compte creer bureau --cle-ssh "$T/bureau_ssh.pub" --reception --destinataires "$T/bureau_age.pub" > /dev/null
"$A" compte creer martin --cle-ssh "$T/martin_ssh.pub" --plisur > /dev/null
"$A" relation ajouter martin bureau > /dev/null
plisur --dossier "$P/martin" identite carte > "$T/martin.carte"
plisur --dossier "$P/bureau" identite carte > "$T/bureau.carte"
plisur --dossier "$P/martin" contact ajouter "$T/bureau.carte" > /dev/null
plisur --dossier "$P/bureau" contact ajouter "$T/martin.carte" > /dev/null
plisur --dossier "$P/martin" contact verifier bureau "$(plisur --dossier "$P/martin" contact numero bureau | tr -cd 0-9)" > /dev/null
plisur --dossier "$P/bureau" contact verifier martin "$(plisur --dossier "$P/bureau" contact numero martin | tr -cd 0-9)" > /dev/null
E=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
plisur --dossier "$P/martin" serveur choisir 10.20.0.2 22 martin "$E" > /dev/null
plisur --dossier "$P/bureau" serveur choisir 10.20.0.2 22 bureau "$E" > /dev/null
head -c 17000000 /dev/urandom > "$T/client.bin"
poste plisur --dossier "$P/martin" envoyer bureau "$T/client.bin" --vers-serveur bureau > "$T/client1.out" 2>&1
r1=$?
en plisur-facteur "$F" tournee > /dev/null 2>&1
poste plisur --dossier "$P/bureau" recevoir --vers "$T/arrivee" > "$T/client2.out" 2>&1
r2=$?
[ "$r1" = 0 ] && [ "$r2" = 0 ] && cmp -s "$T/client.bin" "$T/arrivee/client.bin"
verif client_plisur_par_le_nat $? "17 Mo envoyés et reçus derrière le NAT, MTU 1280 : envoi $r1, réception $r2"
[ "$r1" = 0 ] || tail -n 3 "$T/client1.out" | sed 's/^/  /'
[ "$r2" = 0 ] || tail -n 3 "$T/client2.out" | sed 's/^/  /'
