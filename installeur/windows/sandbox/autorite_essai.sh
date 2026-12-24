#!/bin/sh
# Lancé dans le conteneur du serveur par parcours_guides.ps1 : le § 6 du guide de l'administrateur, « Certificats de
# courte durée », avec une autorité jetable. atelier2 n'entre que par certificat ; un certificat d'une heure et un
# certificat expiré pour la clé que la Sandbox a remise (/tmp/atelier2.pub).
set -eu
cd /tmp
ssh-keygen -q -t ed25519 -N '' -C ac_essai -f ac_essai
plisur-admin autorite installer ac_essai.pub
plisur-admin compte creer atelier2 --certificat
plisur-admin relation ajouter atelier2 cabinet
plisur-admin ssh installer > /dev/null
ssh-keygen -q -s ac_essai -I atelier2@sandbox -n atelier2 -V -5m:+1h atelier2.pub
cp atelier2.pub expire.pub
ssh-keygen -q -s ac_essai -I atelier2@sandbox -n atelier2 -V 20260101:20260102 expire.pub
rm -f ac_essai
test -s atelier2-cert.pub && test -s expire-cert.pub && echo "certificats émis : atelier2-cert.pub, expire-cert.pub"
