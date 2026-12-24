# Construit le paquet MSIX de Plisur (pour le Store) à partir des programmes déjà compilés en release.
# Usage : installeur\windows\msix\construire_msix.ps1 [-Version 0.1.0] [-Sortie <dossier>]
# Le paquet n'est pas signé : le Store le signe. Pour l'installer à la main, il faudrait un certificat approuvé par le
# poste ; ce script n'en crée ni n'en installe aucun.
param([string]$Version = "", [string]$Sortie = "")
$ErrorActionPreference = "Stop"
$racine = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
if ($Version -eq "") {
  $Version = (Select-String -Path (Join-Path $racine "crates\plisur_client\Cargo.toml") -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
}
$cible = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $racine "target" }
if ($Sortie -eq "") { $Sortie = Join-Path $cible "installeur" }
$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName | Select-Object -Last 1
if ($null -eq $makeappx) { throw "makeappx introuvable : installez le SDK Windows" }
$travail = Join-Path $cible "msix_contenu"
if (Test-Path $travail) { Remove-Item -Recurse -Force $travail }
New-Item -ItemType Directory -Force (Join-Path $travail "Images"), $Sortie | Out-Null
foreach ($p in "plisur-interface.exe", "plisur.exe", "plisur-agent.exe", "plisur-mcp.exe") { Copy-Item (Join-Path $cible "release\$p") $travail }
Copy-Item (Join-Path $racine "LICENSE") (Join-Path $travail "LICENCE_AGPL-3.0.txt")
Copy-Item (Join-Path $PSScriptRoot "Images\*.png") (Join-Path $travail "Images")
(Get-Content (Join-Path $PSScriptRoot "AppxManifest.xml") -Raw).Replace('$VERSION$', ($Version -split '-')[0]) |
  Set-Content -Encoding utf8 (Join-Path $travail "AppxManifest.xml")
$msix = Join-Path $Sortie "Plisur-$Version-x64.msix"
& $makeappx.FullName pack /o /d $travail /p $msix
if ($LASTEXITCODE -ne 0) { throw "makeappx pack" }
$h = (Get-FileHash $msix -Algorithm SHA256).Hash.ToLower()
"$h  $(Split-Path $msix -Leaf)" | Set-Content -Encoding ascii "$msix.sha256"
"paquet : $msix"
"sha256 : $h"
