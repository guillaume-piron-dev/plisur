#!/bin/sh
# Banc d'attaque : chaque faille du doc 02 est rejouée, à sa manière, contre un
# vrai serveur Plisur (OpenSSH, plisur-sftp, plisur-facteur) dans l'image du banc, sans réseau. Le nom de chaque
# vérification dit la règle (R-xx du doc 02) et la faille qu'elle rejoue. Prérequis, montés en lecture seule dans
# /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai. Chaque vérification écrit
# « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
T=$(mktemp -d)
chmod 0755 "$T"
for u in dupont cabinet martin; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
/b/age_essai cle "$T/martin_age" "$T/martin_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --plisur --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer martin --cle-ssh "$T/martin.pub" --reception --destinataires "$T/martin_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" facteur preparer > "$T/preparer.out"
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
touch "$T/repere"
sleep 1
# Un lot SFTP par commande : `sftp -b` s'arrête à la première erreur, chaque attaque doit être refusée seule.
refusee() { # refusee <compte> <commande sftp> : 0 si le serveur refuse la commande
  printf '%s\nbye\n' "$2" > "$T/lot1"
  # shellcheck disable=SC2086
  sftp -b "$T/lot1" -i "$T/$1" $O "$1@127.0.0.1" > "$T/lot1.out" 2>&1 && return 1
  # Une connexion refusée n'est pas une commande refusée : comptée comme acceptée, pour que l'essai le dise.
  ! grep -q 'Permission denied (publickey\|Connection refused\|Connection closed by' "$T/lot1.out"
}
printf 'attaque\n' > "$T/attaque_plisur.txt"

# R-01, R-08 (MOVEit CVE-2023-34362, GoAnywhere CVE-2025-10035, CrushFTP CVE-2025-54309, ShareFile CVE-2026-2699) :
# aucune application web, aucune console : le seul port ouvert est celui de SSH, même facteur et autocontrôle lancés.
en plisur-facteur "$F" tournee > /dev/null 2>&1
"$A" verifier --sans-fermer > /dev/null 2>&1
ports=$(awk 'NR > 1 && $4 == "0A" { split($2, a, ":"); print a[2] }' /proc/net/tcp /proc/net/tcp6 | sort -u | tr '\n' ' ')
[ "$ports" = "0016 " ]; verif r01_seul_ssh_ecoute $? "ports en écoute (hex) : ${ports:-aucun}"

# R-06 (CrushFTP CVE-2024-4040, Gladinet CVE-2025-11371, SFTPGo CVE-2026-30914) : rien hors de la vue du compte.
n=0
for p in /etc/passwd /../../etc/passwd /envoyer/../../etc/passwd /envoyer/cabinet/../../../etc/passwd //etc/shadow \
         /proc/self/environ '/envoyer/..%2f..%2fetc%2fpasswd' '/envoyer/cabinet/..\..\etc\passwd'; do
  refusee dupont "get $p $T/vole" || n=$((n + 1))
done
[ "$n" = 0 ] && [ ! -e "$T/vole" ]; verif r06_lecture_hors_vue_refusee $? "$n lecture(s) acceptée(s) sur 8"

# R-03, R-06 (Cleo CVE-2024-50623, CVE-2024-55956) : aucune écriture hors de la boîte d'un destinataire autorisé.
n=0
for p in /../tmp/attaque_plisur_a /attaque_plisur_b /envoyer/attaque_plisur_c /accuses/attaque_plisur_d \
         /envoyer/martin/attaque_plisur_e /envoyer/cabinet/../../attaque_plisur_f /envoyer/cabinet/sous/attaque_plisur_g; do
  refusee dupont "put $T/attaque_plisur.txt $p" || n=$((n + 1))
done
trouves=$(find / -xdev -name 'attaque_plisur_*' -newer "$T/repere" 2> /dev/null | wc -l)
[ "$n" = 0 ] && [ "$trouves" = 0 ]; verif r03_ecriture_hors_zone_refusee $? "$n écriture(s) acceptée(s) sur 7, $trouves fichier(s) trouvé(s)"

# R-06 : ni lien, ni renommage, ni droits, ni dossier : un dépôt n'est qu'un fichier écrit d'un trait.
n=0
for cmd in 'symlink /etc/passwd /envoyer/cabinet/lien' 'ln /etc/passwd /envoyer/cabinet/lien2' \
           'mkdir /envoyer/cabinet/dossier' 'rename /envoyer/cabinet /envoyer/autre' 'chmod 4777 /envoyer/cabinet' \
           'rmdir /envoyer/cabinet'; do
  refusee dupont "$cmd" || n=$((n + 1))
done
[ "$n" = 0 ]; verif r06_ni_lien_ni_renommage $? "$n commande(s) acceptée(s) sur 6"

# R-13 (FileZen CVE-2026-25108), R-03 (Cleo autorun), R-09 (Wing FTP) : un nom de fichier piégé est une donnée, jamais
# une commande, et ne devient jamais un nom de fichier sur le serveur.
# Sans « / » dans les noms : un nom à plusieurs composants serait refusé comme chemin, et l'essai ne prouverait rien.
for nom in '$(touch plisur_pwn_1).txt' ';touch plisur_pwn_2;.txt' '`touch plisur_pwn_3`.lua' 'autorun.bat'; do
  printf 'put %s "/envoyer/cabinet/%s"\nbye\n' "$T/attaque_plisur.txt" "$nom" > "$T/lot_nom"
  # shellcheck disable=SC2086
  sftp -b "$T/lot_nom" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1
done
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
pwn=$(find / -xdev -name 'plisur_pwn_*' 2> /dev/null | wc -l)
pieges=$(find /srv/plisur /var/lib/plisur -name '*touch*' -o -name '*autorun*' 2> /dev/null | wc -l)
remis=$(grep -c '^REMIS' "$T/tournee.out")
[ "$pwn" = 0 ] && [ "$pieges" = 0 ] && [ "$remis" = 4 ]
verif r13_nom_piege_jamais_interprete $? "$remis remis, $pwn commande(s) exécutée(s), $pieges nom(s) piégé(s) sur le disque"
x=$(find /srv/plisur -type f -perm /111 2> /dev/null | wc -l)
[ "$x" = 0 ]; verif r03_aucun_depot_executable $? "$x fichier(s) exécutable(s) dans /srv/plisur"

# R-15 (SFTPGo CVE-2025-24366) : pas de commande SSH, donc ni rsync, ni scp à l'ancienne, ni redirection.
# shellcheck disable=SC2086
ssh -i "$T/dupont" $O dupont@127.0.0.1 rsync --server -logDtpre.iLsfxC . /envoyer/cabinet/ < /dev/null > "$T/rsync.out" 2>&1
a=$?
# shellcheck disable=SC2086
scp -O -i "$T/dupont" $O "$T/attaque_plisur.txt" dupont@127.0.0.1:/envoyer/cabinet/attaque_plisur_scp > /dev/null 2>&1
b=$?
# shellcheck disable=SC2086
timeout 10 ssh -i "$T/dupont" $O -W 127.0.0.1:22 dupont@127.0.0.1 < /dev/null > /dev/null 2>&1
c=$?
[ "$a" != 0 ] && [ "$b" != 0 ] && [ "$c" != 0 ]; verif r15_ni_rsync_ni_scp_ni_redirection $? "codes $a, $b, $c"

# R-12 (Gladinet CVE-2025-30406) : aucune clé livrée dans les programmes ; celles du serveur naissent à l'installation.
k=$(sed -n 's/.*plisur-accuses-hybride:\([A-Za-z0-9_-]\{8\}\).*/\1/p' "$T/preparer.out" | head -n 1)
# La clé elle-même, après l'en-tête constant « AAAAC3NzaC1lZDI1NTE5 » de toute clé ssh-ed25519.
h=$(cut -d' ' -f2 /etc/ssh/ssh_host_ed25519_key.pub | cut -c30-61)
n=0
for b in /b/plisur-admin /b/plisur-sftp /b/plisur-facteur; do
  { [ -n "$k" ] && grep -aqF "$k" "$b"; } && n=$((n + 1))
  grep -aqF "$h" "$b" && n=$((n + 1))
done
[ -n "$k" ] && [ "$n" = 0 ]; verif r12_aucune_cle_dans_les_programmes $? "clé des accusés ${k:-introuvable}…, clé d'hôte ${h}… : $n présence(s)"

# R-16 (Erlang/OTP SSH CVE-2025-32433), R-17 : le protocole SSH est celui d'OpenSSH, jamais réécrit par Plisur.
# shellcheck disable=SC2086
ssh -v -i "$T/dupont" $O dupont@127.0.0.1 true < /dev/null > "$T/version.out" 2>&1
v=$(grep -o 'remote software version [^ ,]*' "$T/version.out" | head -n 1)
echo "$v" | grep -q 'OpenSSH_'; verif r16_ssh_d_openssh $? "${v:-version introuvable}"

# R-18 (Terrapin CVE-2023-48795) : échange de clés strict annoncé.
grep -q 'kex-strict-s-v00@openssh.com' "$T/version.out" || ssh -vv -i "$T/dupont" $O dupont@127.0.0.1 true < /dev/null 2>&1 | grep -q 'kex-strict-s-v00@openssh.com'
verif r18_kex_strict $? "kex-strict-s-v00@openssh.com"

# En dernier : les échecs d'authentification déclenchent PerSourcePenalties d'OpenSSH pour 127.0.0.1.
# R-07 (CrushFTP CVE-2025-31161, CVE-2025-2825) : une seule méthode d'authentification, la clé.
# shellcheck disable=SC2086
ssh -v -o PubkeyAuthentication=no -o PreferredAuthentications=password,keyboard-interactive $O -o BatchMode=yes \
    dupont@127.0.0.1 true > "$T/auth.out" 2>&1
r=$?; m=$(grep -o 'Authentications that can continue: [a-z,-]*' "$T/auth.out" | head -n 1)
[ "$r" != 0 ] && [ "$m" = 'Authentications that can continue: publickey' ]
verif r07_seule_la_cle "$?" "${m:-aucune méthode annoncée} (code $r)"

# R-09 (Wing FTP CVE-2025-47812) : un nom de compte piégé n'ouvre rien et ne s'écrit nulle part comme code.
n=0
for u in 'dupont%00x' 'dupont;id' '../dupont' 'dupont]]..os.execute(1)--' 'DUPONT'; do
  # shellcheck disable=SC2086
  ssh -i "$T/dupont" $O "$u@127.0.0.1" true > /dev/null 2>&1 && n=$((n + 1))
done
[ "$n" = 0 ] && ! grep -rqs 'os.execute' /run /var/lib/plisur /srv/plisur
verif r09_compte_piege_refuse "$?" "$n compte(s) piégé(s) ouvert(s) sur 5"
