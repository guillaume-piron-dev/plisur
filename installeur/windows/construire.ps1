# Construit l'installeur Windows de Plisur (MSI par utilisateur) : programmes en release, puis WiX 5.
# Usage : installeur\windows\construire.ps1 [-Version 0.1.0] [-Wix <chemin de wix.exe>] [-Sortie <dossier>]
# Prérequis : Rust, et WiX 5 (dotnet tool install wix --version 5.0.2 ; licence MS-RL). Les versions 6 et suivantes
# de WiX demandent d'accepter un contrat de maintenance : ce script ne le fait pas à votre place.
param([string]$Version = "", [string]$Wix = "wix", [string]$Sortie = "")
$ErrorActionPreference = "Stop"
$racine = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
if ($Version -eq "") {
  $Version = (Select-String -Path (Join-Path $racine "crates\plisur_client\Cargo.toml") -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
}
# Windows Installer ne connaît que des nombres : 0.9.0-rc1 s'installe comme 0.9.0, le nom du fichier garde tout.
$numero = ($Version -split '-')[0]
$cible = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $racine "target" }
if ($Sortie -eq "") { $Sortie = Join-Path $cible "installeur" }
New-Item -ItemType Directory -Force $Sortie | Out-Null
# Les chemins du poste qui construit restent hors des programmes : les messages d'erreur des bibliothèques citeraient
# leur source (pentest du 24/12 : « C:\Users\<nom>\.cargo\registry\… » des centaines de fois par programme).
# Encodés (séparateur 0x1f), parce qu'un chemin peut contenir des espaces ; rendus tels quels à la fin. Ils remplacent
# les rustflags de .cargo/config.toml : ceux-ci sont repris (runtime C lié, moteur série de curve25519-dalek, sans
# lequel plisur_signature refuse de compiler ; essai du 24/12).
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$avant = $env:CARGO_ENCODED_RUSTFLAGS
$drapeaux = @("-C", "target-feature=+crt-static", "--cfg", 'curve25519_dalek_backend="serial"',
  "--remap-path-prefix=$cargoHome=/cargo", "--remap-path-prefix=$racine=/plisur", "--remap-path-prefix=$cible=/cible")
# La bibliothèque standard : avec le composant rust-src, rustc cite ses sources sous la chaîne installée
# (« C:\Users\<nom>\.rustup\toolchains\… », chaîne 140) au lieu de /rustc/<commit>.
$drapeaux += "--remap-path-prefix=$((rustc --print sysroot).Trim())=/rustup"
if ($env:RUSTFLAGS) { $drapeaux = @($env:RUSTFLAGS -split ' ' | Where-Object { $_ }) + $drapeaux }
$env:CARGO_ENCODED_RUSTFLAGS = $drapeaux -join [char]0x1f
# Le C d'aws-lc, compilé par cl.exe : /d1trimfile retire le cache de Cargo des __FILE__, sous ses deux formes (longue
# et courte, 8.3, que la chaîne 140 a trouvées toutes les deux).
$cflagsAvant = $env:CFLAGS
$court = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($cargoHome).ShortPath
$env:CFLAGS = (@($env:CFLAGS, "/d1trimfile:$cargoHome\", "/d1trimfile:$court\") | Where-Object { $_ }) -join ' '
Push-Location $racine
try {
  cargo build --release --locked -p plisur_interface -p plisur_client --bins
  if ($LASTEXITCODE -ne 0) { throw "compilation" }
  $msi = Join-Path $Sortie "Plisur-$Version-x64.msi"
  & $Wix build (Join-Path $PSScriptRoot "plisur.wxs") -arch x64 -d "Version=$numero" -d "Binaires=$(Join-Path $cible 'release')" -d "Racine=$racine" -o $msi
  if ($LASTEXITCODE -ne 0) { throw "wix build" }
  $h = (Get-FileHash $msi -Algorithm SHA256).Hash.ToLower()
  "$h  $(Split-Path $msi -Leaf)" | Set-Content -Encoding ascii "$msi.sha256"
  "installeur : $msi"
  "sha256     : $h"
} finally { Pop-Location; $env:CARGO_ENCODED_RUSTFLAGS = $avant; $env:CFLAGS = $cflagsAvant }
