#!/bin/sh
# Le client à l'écran sur un Linux de bureau sous Wayland (doc 18 § 4) : une Fedora neuve, le compositeur sway sans écran
# physique (wlroots « headless », rendu logiciel), Xwayland coupé et DISPLAY retiré : la fenêtre ne peut s'ouvrir qu'en
# Wayland natif. Puis, au clavier seul (wtype, clavier virtuel du protocole Wayland) : Tab, un nom, Tab, Entrée, et
# l'identité doit naître sur le disque. Machine virtuelle jetable : banc/machine.ps1 -Famille fedora
# -Essai essai_machine_wayland.sh -Fichier <plisur-interface, version optimisée>. Copiés avant : /pa (le programme),
# /e (essais). Lancé en root ; le compositeur et le client tournent sous le compte « essai ». Captures dans /r.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r)"
U=essai
UID_U=$(id -u "$U")
RUN=/run/user/$UID_U
T=$(runuser -u "$U" -- mktemp -d)
D="$T/dossier"
runuser -u "$U" -- mkdir -p "$D"
P=/pa/plisur-interface
chmod 0755 "$P"
comme() { runuser -u "$U" -- env XDG_RUNTIME_DIR="$RUN" HOME="$T" "$@"; }

# 1. Le bureau minimal, depuis les dépôts de la distribution.
dnf install -y -q sway grim wtype dejavu-sans-fonts > "$T/dnf.out" 2>&1
r=$?
verif paquets_du_bureau $r "$(rpm -q sway grim wtype | tr '\n' ' ')"
[ "$r" = 0 ] || tail -n 5 "$T/dnf.out" | sed 's/^/  /'

# 2. sway sans écran physique, Xwayland coupé.
printf 'output HEADLESS-1 resolution 1280x800\nxwayland disable\ndefault_border none\n' > "$T/sway.conf"
chown "$U" "$T/sway.conf"
comme WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c "$T/sway.conf" > "$T/sway.log" 2>&1 &
W=""
i=0
while [ "$i" -lt 30 ] && [ -z "$W" ]; do
    sleep 1
    W=$(ls "$RUN" 2> /dev/null | grep -E '^wayland-[0-9]+$' | head -n 1)
    i=$((i + 1))
done
S=$(ls "$RUN"/sway-ipc.*.sock 2> /dev/null | head -n 1)
[ -n "$W" ] && [ -n "$S" ]
verif compositeur_wayland $? "sway $(sway --version | cut -d' ' -f3), $W"
[ -n "$W" ] || tail -n 5 "$T/sway.log" | sed 's/^/  /'
wl() { comme WAYLAND_DISPLAY="$W" SWAYSOCK="$S" "$@"; }
# Sans écran ni clavier, le siège de sway n'a pas de clavier : chaque wtype en crée un, envoie ses touches et le retire
# aussitôt, avant que le client ait pu s'y abonner (vu au diagnostic : appui reçu sans relâchement, puis « leave »).
# Un bureau réel a un clavier permanent : un wtype qui ne fait qu'attendre en tient lieu, avant le lancement du client.
wl wtype -s 300000 > /dev/null 2>&1 &
sleep 1

# 3. Le client, en Wayland natif seulement (DISPLAY retiré, Xwayland coupé), sur un dossier neuf.
runuser -u "$U" -- env -u DISPLAY XDG_RUNTIME_DIR="$RUN" HOME="$T" WAYLAND_DISPLAY="$W" PLISUR_THEME=clair \
    "$P" --dossier "$D" > "$T/client.log" 2>&1 &
CLIENT=$!
sleep 8
wl swaymsg -t get_tree > "$T/arbre.json" 2>&1
grep -o '"shell": *"[a-z_]*"' "$T/arbre.json" | sort -u > "$T/shell"
kill -0 "$CLIENT" 2> /dev/null && grep -q '"name": *"Plisur"' "$T/arbre.json" && grep -q 'xdg_shell' "$T/shell" \
    && ! grep -q xwayland "$T/shell"
verif fenetre_wayland_native $? "$(tr '\n' ' ' < "$T/shell")"
[ -s "$T/client.log" ] && head -n 5 "$T/client.log" | cut -c1-160 | sed 's/^/  /'

# 4. L'écran est dessiné : la capture a de la matière (texte, boutons), pas un aplat.
wl grim -t ppm "$T/premier.ppm"
wl grim "$T/premier.png"
couleurs() { python3 -c 'import sys
d = open(sys.argv[1], "rb").read()
# En-tête P6 : quatre champs, puis les pixels.
champs, pos = [], 0
while len(champs) < 4:
    while d[pos:pos + 1].isspace():
        pos += 1
    debut = pos
    while not d[pos:pos + 1].isspace():
        pos += 1
    champs.append(d[debut:pos])
px = d[pos + 1:]
print(len({px[i:i + 3] for i in range(0, len(px), 3)}))' "$1"; }
n=$(couleurs "$T/premier.ppm" 2> /dev/null || echo 0)
[ "$n" -ge 20 ]
verif ecran_dessine $? "$n couleurs dans la capture (1280x800)"

# 5. Au clavier seul : Tab vers le nom, le nom, Tab vers le bouton, Entrée (puis Espace si Entrée n'a rien fait).
wl wtype -k Tab
sleep 1
wl wtype "Cabinet Wayland"
sleep 1
wl wtype -k Tab
sleep 1
wl wtype -k Return
touche=Entrée
sleep 4
if [ ! -s "$D/identite.txt" ]; then
    wl wtype -k space
    touche=Espace
    sleep 4
fi
[ -s "$D/identite.txt" ] && [ -s "$D/kit_de_recuperation.txt" ] && grep -q 'Cabinet Wayland' "$D/identite.txt"
verif identite_creee_au_clavier $? "Tab, nom, Tab, $touche ; $(ls "$D" | tr '\n' ' ')"

# 6. L'écran a changé (identité affichée), et le client n'a rien signalé de travers.
wl grim -t ppm "$T/apres.ppm"
wl grim "$T/apres.png"
! cmp -s "$T/premier.ppm" "$T/apres.ppm"
verif ecran_apres_identite $? "$(couleurs "$T/apres.ppm" 2> /dev/null) couleurs"
kill -0 "$CLIENT" 2> /dev/null && ! grep -qiE 'panicked|erreur' "$T/client.log"
verif client_sans_erreur $? "$(wc -l < "$T/client.log") ligne(s) au journal du client"

mkdir -p /r
cp "$T/premier.png" /r/wayland_premier_ecran.png 2> /dev/null
cp "$T/apres.png" /r/wayland_apres_identite.png 2> /dev/null
chown -R "$U" /r
kill "$CLIENT" 2> /dev/null
pkill -u "$U" -x wtype
wl swaymsg exit > /dev/null 2>&1
