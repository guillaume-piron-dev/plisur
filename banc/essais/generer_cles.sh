#!/bin/sh
# Génère les clés d'essai du banc (jamais versionnées : banc/cles_essai/ est dans .gitignore).
set -eu
K=/k
[ -f "$K/hote_ed25519" ] || ssh-keygen -q -t ed25519 -N "" -C "banc-plisur-hote" -f "$K/hote_ed25519"
for u in essai_alice essai_bob essai_refus essai_nologin dupont cabinet; do
    [ -f "$K/$u" ] || ssh-keygen -q -t ed25519 -N "" -C "banc-plisur-$u" -f "$K/$u"
done
pub=$(cut -d ' ' -f 1,2 "$K/hote_ed25519.pub")
printf '[127.0.0.1]:2222 %s\n127.0.0.1 %s\n' "$pub" "$pub" > "$K/known_hosts"
ssh-keygen -lf "$K/hote_ed25519.pub"
