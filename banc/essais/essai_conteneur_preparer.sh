#!/bin/sh
# Essai de l'image du serveur (cargo xtask conteneur), dans le conteneur du serveur : clés d'essai dans /k (volume
# partagé avec le client), comptes dupont -> cabinet, puis ssh installer. /b : age_essai (essai seulement).
set -eu
K=/k
ssh-keygen -q -t ed25519 -N '' -f "$K/dupont"
ssh-keygen -q -t ed25519 -N '' -f "$K/cabinet"
/b/age_essai cle "$K/cabinet_age" "$K/cabinet_age.pub"
plisur-admin compte creer cabinet --cle-ssh "$K/cabinet.pub" --reception --plisur --destinataires "$K/cabinet_age.pub"
plisur-admin compte creer dupont --cle-ssh "$K/dupont.pub"
plisur-admin relation ajouter dupont cabinet
plisur-admin ssh installer
