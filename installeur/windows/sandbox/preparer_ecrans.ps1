# Prépare des dossiers de démonstration pour regarder l'interface (aucun réseau) :
#   ecran_vide  : premier lancement ;
#   ecran_alice : Alice, un serveur choisi, Bob vérifié, Carole à vérifier.
param([string]$Cli, [string]$Racine)
$ErrorActionPreference = "Stop"
foreach ($n in "ecran_vide", "ecran_alice", "ecran_bob", "ecran_carole") {
  $d = Join-Path $Racine $n; if (Test-Path $d) { throw "$d existe déjà : donnez une racine neuve" }; New-Item -ItemType Directory -Force $d | Out-Null
}
$a = Join-Path $Racine "ecran_alice"; $b = Join-Path $Racine "ecran_bob"; $c = Join-Path $Racine "ecran_carole"
& $Cli --dossier $a identite creer --nom "Alice" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "identite creer" }
# EXG-18 : la Sandbox n'a pas de réseau (plisur.wsb) ; l'identité y naît, protégée par DPAPI, et son kit de
# récupération se vérifie sur place.
$kit = Join-Path $a "kit_de_recuperation.txt"
& $Cli --dossier $a kit verifier $kit
if ($LASTEXITCODE -ne 0) { throw "kit verifier" }
$reseau = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object Status -eq "Up").Count
"EXG-18 : identité créée et kit vérifié, cartes réseau actives dans la Sandbox : $reseau"
& $Cli --dossier $b identite creer --nom "Cabinet Martin" | Out-Null
& $Cli --dossier $c identite creer --nom "Carole" | Out-Null
& $Cli --dossier $b identite carte | Out-File -Encoding ascii (Join-Path $Racine "carte_bob.txt")
& $Cli --dossier $c identite carte | Out-File -Encoding ascii (Join-Path $Racine "carte_carole.txt")
& $Cli --dossier $a serveur choisir plisur.exemple.fr 22 alice ("SHA256:" + ("A" * 43)) | Out-Null
if ($LASTEXITCODE -ne 0) { throw "serveur choisir" }
& $Cli --dossier $a contact ajouter (Join-Path $Racine "carte_bob.txt") | Out-Null
& $Cli --dossier $a contact ajouter (Join-Path $Racine "carte_carole.txt") | Out-Null
$num = (& $Cli --dossier $a contact numero "Cabinet Martin" | Out-String) -replace '[^0-9 ]', ' '
$num = ($num -split '\s+' | Where-Object { $_ -match '^\d{5}$' }) -join ' '
& $Cli --dossier $a contact verifier "Cabinet Martin" $num
if ($LASTEXITCODE -ne 0) { throw "contact verifier" }
& $Cli --dossier $a contact lister
