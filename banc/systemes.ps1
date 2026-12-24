# Mesure, pour chaque système, la version d'OpenSSH proposée par sa distribution et celle de sa bibliothèque C.
# Lance banc/essais/sonde_systeme.sh dans l'image officielle de chaque système (téléchargement des images).
# Résultat : banc/resultats/systemes/mesure.txt (doc 19).
$ErrorActionPreference = 'Continue'
$essais = Join-Path $PSScriptRoot 'essais'
$sortie = Join-Path $PSScriptRoot 'resultats\systemes'
New-Item -ItemType Directory -Force $sortie | Out-Null
$out = Join-Path $sortie 'mesure.txt'
"debut $(Get-Date -Format s)" | Out-File $out -Encoding utf8
$images = 'debian:11','debian:12','debian:13','ubuntu:20.04','ubuntu:22.04','ubuntu:24.04','ubuntu:26.04',
          'almalinux:8','almalinux:9','almalinux:10','fedora:43','opensuse/leap:15.6','alpine:latest','archlinux:latest'
foreach ($i in $images) {
    "== $i" | Out-File $out -Append -Encoding utf8
    $r = & docker run --rm -v "${essais}:/m:ro" $i sh /m/sonde_systeme.sh 2>$null
    if (-not $r) { $r = 'indisponible (image absente ou erreur)' }
    $r | Out-File $out -Append -Encoding utf8
}
"fin $(Get-Date -Format s)" | Out-File $out -Append -Encoding utf8
Get-Content $out
