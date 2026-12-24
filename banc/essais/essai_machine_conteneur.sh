#!/bin/sh
# L'image du serveur sur un vrai hôte (doc 18 § 4) : Fedora, SELinux en mode strict, Podman en root, lancée comme le dit
# conteneur/lisez_moi.md (dix capacités, no-new-privileges, quatre volumes nommés). Machine virtuelle jetable :
# banc/machine.ps1 -Famille fedora -Essai essai_machine_conteneur.sh -Fichier <image.tar> (docker save de l'image que
# construit cargo xtask conteneur). Copiés avant : /pa (l'image), /b (age_essai), /e (essais). Lancé en root.
# /e, /b et /k sont montés dans le conteneur pour l'essai seulement (étiquette SELinux partagée, « z ») ; ils ne font
# pas partie de la commande du lisez-moi.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
T=$(mktemp -d)
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), SELinux $(getenforce)"
debut=$(date +%s)
C=plisur
PORT=2022

# 1. Podman depuis les dépôts de la distribution, puis l'image telle que construite, sans aucune clé.
command -v podman > /dev/null 2>&1 || dnf install -y -q podman > "$T/dnf.out" 2>&1
podman --version > "$T/v" 2>&1
verif podman_present $? "$(cat "$T/v")"
podman load -q -i /pa/plisur_serveur.tar > "$T/load" 2>&1
r=$?
IMAGE=$(podman images --format '{{.Repository}}:{{.Tag}}' | grep 'plisur-serveur:' | head -n 1)
[ "$r" = 0 ] && [ -n "$IMAGE" ]
verif image_chargee $? "$IMAGE"
n=$(podman run --rm --network none --entrypoint sh "$IMAGE" -c \
    'ls /etc/ssh/ssh_host_* /etc/plisur/facteur/cle_accuses* 2> /dev/null | wc -l')
[ "$n" = 0 ]
verif image_sans_cle $? "$n clé(s) dans l'image"

# 2. Le port 22 de l'hôte est à son propre OpenSSH : le serveur Plisur est publié sur un autre port.
pris=$(ss -Hltn 'sport = :22' | wc -l)
echo "INFO port 22 de l'hôte : $pris écoute(s) (son OpenSSH) ; Plisur publié sur $PORT"
mkdir -p /k
podman run -d --name "$C" -p "$PORT:22" \
    --cap-drop ALL --security-opt no-new-privileges \
    --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER --cap-add FSETID --cap-add SETUID --cap-add SETGID \
    --cap-add SYS_CHROOT --cap-add NET_BIND_SERVICE --cap-add KILL --cap-add AUDIT_WRITE \
    -v plisur_ssh:/etc/ssh -v plisur_config:/etc/plisur -v plisur_comptes:/srv/plisur -v plisur_journal:/var/lib/plisur \
    -v /e:/e:ro,z -v /b:/b:ro,z -v /k:/k:z \
    "$IMAGE" > "$T/run" 2>&1
r=$?
attendre() {
    i=0
    while [ "$i" -lt 90 ]; do
        [ "$(podman logs "$C" 2>&1 | grep -c "$1")" -ge "$2" ] && return 0
        sleep 1
        i=$((i + 1))
    done
    return 1
}
attendre "OpenSSH démarré" 1
d=$?
[ "$r" = 0 ] && [ "$d" = 0 ]
verif demarre_sous_podman $? "run $r ; $(podman logs "$C" 2>&1 | grep -o 'empreinte .*' | head -n 1)"
[ "$d" = 0 ] || podman logs "$C" 2>&1 | tail -n 10 | sed 's/^/  /'
empreinte() { podman exec "$C" ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2; }
avant=$(empreinte)
podman exec "$C" sh -c 'test -s /etc/ssh/ssh_host_ed25519_key && test -s /etc/plisur/facteur/cle_accuses'
verif cles_creees_au_premier_demarrage $? "$avant"

# 3. Comptes, relation et ssh installer dans le conteneur : l'essai réel de Landlock et seccomp, sous le profil seccomp
# de Podman et SELinux.
podman exec "$C" sh /e/essai_conteneur_preparer.sh > "$T/preparer" 2>&1
r=$?
[ "$r" = 0 ] && grep -q 'Landlock et seccomp appliqués' "$T/preparer"
verif enfermement_sous_podman $? "code $r ; $(grep -o 'enfermement essayé[^O]*' "$T/preparer" | head -n 1)"
[ "$r" = 0 ] || tail -n 5 "$T/preparer" | sed 's/^/  /'

# 4. Un dépôt par SFTP depuis l'hôte, par le port publié, remis par le facteur du conteneur, déchiffré à l'identique.
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
printf 'Facture du conteneur\n' > "$T/facture.txt"
printf 'put %s /envoyer/cabinet/facture.txt\nbye\n' "$T/facture.txt" > "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -P "$PORT" -i /k/dupont $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
verif depot_sftp_par_le_port_publie $? "$(ssh -V 2>&1 | cut -d, -f1)"
remis=1
i=0
while [ "$i" -lt 150 ]; do
    if podman exec "$C" sh -c 'ls /srv/plisur/comptes/cabinet/entree/*.age 2> /dev/null | grep -qv manifeste'; then
        remis=0
        break
    fi
    sleep 1
    i=$((i + 1))
done
verif remise_par_le_facteur $remis "en ${i} s"
clair=$(podman exec "$C" sh -c 'f=$(ls /srv/plisur/comptes/cabinet/entree/*.age | grep -v manifeste | head -n 1); \
    /b/age_essai dechiffrer /k/cabinet_age "$f"')
[ "$clair" = "Facture du conteneur" ]
verif dechiffrement_identique $? "cabinet retrouve le fichier"

# 5. Les durées de conservation au premier tour (sans systemd, demarrage.sh), puis l'autocontrôle sans écart critique.
attendre "REGLAGES " 1
verif conservation_dans_le_conteneur $? "$(podman logs "$C" 2>&1 | grep '^REGLAGES' | head -n 1 | cut -c1-80)"
podman exec "$C" plisur-admin verifier --sans-fermer > "$T/verifier" 2>&1
r=$?
[ "$r" != 2 ]
verif verifier_sans_critique $? "code $r ; $(grep -c '^OK' "$T/verifier") OK, $(grep -c '^AVERT' "$T/verifier") avertissement(s)"
grep -E '^(AVERT|CRITIQUE)' "$T/verifier" | cut -c1-150 | sed 's/^/  /'

# 6. Relancé, le serveur garde ses clés (elles sont dans ses volumes).
podman restart "$C" > /dev/null 2>&1
attendre "OpenSSH démarré" 2
apres=$(empreinte)
[ -n "$avant" ] && [ "$apres" = "$avant" ]
verif cles_gardees_au_redemarrage $? "$apres"

# 7. Aucun refus de SELinux pendant l'essai.
{ ausearch --input-logs -m AVC,USER_AVC -ts "$(date -d "@$debut" '+%m/%d/%Y')" "$(date -d "@$debut" '+%H:%M:%S')" < /dev/null 2> /dev/null
  journalctl --since "@$debut" --no-pager -o cat 2> /dev/null; } | grep 'avc: *denied' > "$T/avc.out"
n=$(wc -l < "$T/avc.out")
[ "$n" = 0 ]
verif aucun_refus_selinux $? "$n refus pendant l'essai, dont $(grep -c 'plisur' "$T/avc.out") qui nomment Plisur"
head -n 5 "$T/avc.out" | cut -c1-200 | sed 's/^/  /'
podman stop -t 10 "$C" > /dev/null 2>&1
