#!/bin/sh
# Graines de la cible « admin » (#9) : un exemple de chaque fichier que lit plisur-admin, précédé de l'octet qui choisit
# le lecteur (voir fuzz_targets/admin.rs). Écrit dans fuzz/corpus/admin (hors dépôt).
set -eu
cd "$(dirname "$0")"
D=corpus/admin
mkdir -p "$D"
graine() { printf "$1" > "$D/$2"; cat >> "$D/$2"; }
graine '\000' annuaire <<'FIN'
nom;cle_ssh;certificat;reception;plisur
jean_dupont;"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";non;oui;non
cabinet;;oui;oui;oui
FIN
graine '\001' derogation <<'FIN'
# dérogation D9
port 2222
FIN
graine '\002' sshd <<'FIN'
Port 22
AllowGroups plisur-comptes admins
FIN
graine '\003' revoques <<'FIN'
# Comptes révoqués
dupont
FIN
graine '\004' destinataires <<'FIN'
cabinet
atelier
FIN
graine '\005' anonymiser <<'FIN'
dupont cabinet atelier
2026-12-23 dupont a déposé pour cabinet ; atelier refusé (dupont-2 et cabinet_b sont d'autres mots)
FIN
ls "$D" | wc -l
