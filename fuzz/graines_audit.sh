#!/bin/sh
# Graines de la cible « audit » (#9) : ce qu'envoie un vrai serveur OpenSSH avant l'échange de clés : sa ligne de
# version (précédée d'une bannière), un paquet KEXINIT complet et sa seule charge. Écrit dans fuzz/corpus/audit (hors
# dépôt).
set -eu
cd "$(dirname "$0")"
D=corpus/audit
mkdir -p "$D"
printf 'SSH-2.0-OpenSSH_10.0p2 Debian-7\r\n' > "$D/version"
printf 'Bienvenue\r\nAccès réservé\r\nSSH-2.0-OpenSSH_10.0p2 Debian-7\r\n' > "$D/version_apres_banniere"
python3 - "$D" <<'FIN'
import os, struct, sys
d = sys.argv[1]
def liste(noms): b = ",".join(noms).encode(); return struct.pack(">I", len(b)) + b
listes = [
    ["mlkem768x25519-sha256", "kex-strict-s-v00@openssh.com"],
    ["ssh-ed25519"],
    ["aes256-gcm@openssh.com"], ["aes256-gcm@openssh.com"],
    ["hmac-sha2-256-etm@openssh.com"], ["hmac-sha2-256-etm@openssh.com"],
    ["none"], ["none"], [], [],
]
charge = bytes([20]) + bytes(16) + b"".join(liste(l) for l in listes) + bytes([0]) + bytes(4)
remplissage = 8 - (len(charge) + 5) % 8 + 8
paquet = struct.pack(">I", len(charge) + remplissage + 1) + bytes([remplissage]) + charge + bytes(remplissage)
open(os.path.join(d, "kexinit_charge"), "wb").write(charge)
open(os.path.join(d, "kexinit_paquet"), "wb").write(paquet)
FIN
ls "$D"
