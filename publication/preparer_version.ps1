# Publie la signature d'une version de Plisur (doc 18 § 3), sur le poste de Guillaume, en une commande :
#   1. télécharge les fichiers de la version (brouillon créé par l'intégration continue, publication.yml) ;
#   2. vérifie l'attestation de provenance de chacun : construit par ce dépôt, par ce workflow, sur GitHub ; puis que
#      rien n'y contient de clé, de nom d'essai ni de chemin de construction (verifier_livrables.sh, dans Docker) ;
#   3. les signe sous WSL avec la clé de Guillaume (signer_version.sh : SHA256SUMS.asc, dépôt apt signé) ;
#   4. ajoute SHA256SUMS, SHA256SUMS.asc, la clé publique et le dépôt apt signé (depot_apt.tar.gz, que le workflow du
#      site pose en ligne après avoir vérifié sa signature) à la version.
# Rien de secret ne quitte le poste. Publier la version (retirer le brouillon) reste à faire sur GitHub, à la main.
#
# Usage : powershell -ExecutionPolicy Bypass -File publication\preparer_version.ps1 -Version v0.1.0
param(
    [Parameter(Mandatory = $true)][string]$Version,
    # Le dépôt GitHub (propriétaire/nom) ; par défaut celui d'origin de ce clone.
    [string]$Depot = "",
    [string]$Dossier = "$env:USERPROFILE\cibles\publication"
)
$ErrorActionPreference = "Stop"
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Depot) {
    $origine = git -C $ici remote get-url origin
    if ($origine -notmatch 'github\.com[:/]([^/]+/[^/.]+?)(\.git)?$') { throw "dépôt d'origine illisible : $origine" }
    $Depot = $Matches[1]
}
$cible = Join-Path $Dossier $Version
New-Item -ItemType Directory -Force $cible | Out-Null
Write-Output "1. Fichiers de $Version, depuis $Depot, dans $cible"
gh release download $Version -R $Depot -D $cible --clobber
if ($LASTEXITCODE -ne 0) { throw "téléchargement impossible" }
Write-Output "2. Attestations de provenance"
$fichiers = Get-ChildItem $cible -File | Where-Object { $_.Name -notmatch '^(SHA256SUMS|cle_publique_versions\.asc|depot_apt\.tar\.gz)' }
foreach ($f in $fichiers) {
    gh attestation verify $f.FullName -R $Depot --signer-workflow "$Depot/.github/workflows/publication.yml" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "$($f.Name) : provenance NON vérifiée, rien n'est signé" }
    Write-Output "   OK $($f.Name)"
}
Write-Output "2 bis. Ni clé, ni nom d'essai, ni chemin de construction dans les fichiers (verifier_livrables.sh, Docker)"
$racine = (Resolve-Path (Join-Path $ici "..")).Path
$outils = "apt-get -qq update > /dev/null && DEBIAN_FRONTEND=noninteractive apt-get -qq install -y --no-install-recommends dpkg-dev rpm2cpio cpio msitools binutils unzip xz-utils > /dev/null"
docker run --rm -v "${racine}:/src:ro" -v "${cible}:/l:ro" debian:13 sh -c "$outils && sh /src/publication/verifier_livrables.sh /src /l"
if ($LASTEXITCODE -ne 0) { throw "un fichier de la version contient une clé, un nom d'essai ou un chemin de construction : rien n'est signé" }
Write-Output "3. Signature sous WSL (GnuPG demande la phrase de passe)"
# wsl.exe efface les barres obliques inverses : « C:\Users\x » arriverait « C:Usersx » à wslpath.
function ConvertTo-CheminWsl([string]$chemin) {
    $converti = wsl wslpath -a ($chemin -replace '\\', '/')
    if ($LASTEXITCODE -ne 0 -or -not $converti) { throw "chemin illisible depuis WSL, rien n'est signé : $chemin" }
    return "$converti".Trim()
}
$wslCible = ConvertTo-CheminWsl $cible
$wslIci = ConvertTo-CheminWsl $ici
wsl sh "$wslIci/signer_version.sh" "$wslCible"
if ($LASTEXITCODE -ne 0) { throw "signature impossible" }
wsl tar -czf "$wslCible/depot_apt.tar.gz" -C "$wslCible" depot_apt
if ($LASTEXITCODE -ne 0) { throw "archive du dépôt apt impossible" }
Write-Output "4. Ajout à la version"
gh release upload $Version -R $Depot --clobber (Join-Path $cible "SHA256SUMS") (Join-Path $cible "SHA256SUMS.asc") (Join-Path $cible "cle_publique_versions.asc") (Join-Path $cible "depot_apt.tar.gz")
if ($LASTEXITCODE -ne 0) { throw "ajout impossible" }
Write-Output "Fait. Publier la version sur GitHub : le workflow du site pose alors le dépôt apt en ligne."
