# Essaie un ou plusieurs MSI de Plisur sur un Windows neuf : Windows Sandbox, sans réseau, compte WDAGUtilityAccount.
# Pour chaque MSI (dans l'ordre des versions) : installation sans droits d'administrateur, premier lancement de
# `plisur diagnostic`, désinstallation ; avec le dernier, s'il démarre, identités d'essai et images des écrans (aucun
# nom de compte personnel n'y paraît). Prérequis : Windows 11 Pro ou Entreprise, fonction « Windows Sandbox » activée.
# Usage : installeur\windows\sandbox\essayer.ps1 -Msi <a.msi>[,<b.msi>] [-Travail <dossier neuf>] [-Attente 1800] [-Parcours]
# -Parcours : à la place, le parcours d'un utilisateur qui n'a que le MSI (dedans_vierge.ps1), du double-clic au premier
# fichier rangé dans Mon coffre ; échoue si une seule étape manque. À faire avant chaque version (doc 18 § 4).
# Résultat : <Travail>\sortie\journal.txt, les journaux de msiexec et <Travail>\sortie\ecrans\*.png.
# -Coffre <dossier> : à la place, Mon coffre à la vraie souris, avec le vrai Explorateur (dedans_coffre.ps1) ; <dossier>
# contient plisur.exe et plisur-interface.exe.
param([string[]]$Msi = @(), [string]$Coffre = "", [string]$Travail = "", [int]$Attente = 1800, [switch]$Parcours)
$ErrorActionPreference = "Stop"
if (-not $Msi -and $Coffre -eq "") { throw "donnez -Msi <a.msi>, ou -Coffre <dossier des programmes>" }
if ($Travail -eq "") { $Travail = Join-Path $env:TEMP ("plisur_sandbox_" + (Get-Date -Format "yyyyMMdd_HHmmss")) }
if (Test-Path $Travail) { throw "$Travail existe déjà : donnez un dossier neuf (rien n'est jamais effacé ici)" }
$entree = Join-Path $Travail "entree"; $sortie = Join-Path $Travail "sortie"
New-Item -ItemType Directory -Force $entree, $sortie | Out-Null
foreach ($m in $Msi) { Copy-Item (Resolve-Path $m) $entree }
if ($Coffre) { foreach ($f in "plisur.exe", "plisur-interface.exe") { Copy-Item (Join-Path (Resolve-Path $Coffre) $f) $entree } }
$dedans = if ($Coffre) { "dedans_coffre.ps1" } elseif ($Parcours) { "dedans_vierge.ps1" } else { "dedans.ps1" }
foreach ($f in $dedans, "preparer_ecrans.ps1", "capture_onglet.ps1", "captures_ecrans.ps1") {
  Copy-Item (Join-Path $PSScriptRoot $f) $entree
}
$wsb = Join-Path $Travail "plisur.wsb"
@"
<Configuration>
  <VGpu>Disable</VGpu>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <PrinterRedirection>Disable</PrinterRedirection>
  <MappedFolders>
    <MappedFolder><HostFolder>$entree</HostFolder><SandboxFolder>C:\entree</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$sortie</HostFolder><SandboxFolder>C:\sortie</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\entree\$dedans</Command></LogonCommand>
</Configuration>
"@ | Set-Content -Encoding utf8 $wsb
# Une seule Windows Sandbox à la fois : on n'en lance pas une seconde, et celle-ci est arrêtée si elle ne finit pas.
$wsbCli = Get-Command wsb -ErrorAction SilentlyContinue
function Bacs { if ($wsbCli) { @([regex]::Matches((& wsb list 2>&1 | Out-String), '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}') | ForEach-Object Value) } else { @() } }
if (@(Bacs).Count -gt 0) { throw "une Windows Sandbox tourne déjà : rien lancé" }
Start-Process $wsb
"Windows Sandbox lancée ($wsb) ; attente de la fin, $Attente s au plus"
$fin = Join-Path $sortie "fini.txt"
for ($t = 0; $t -lt $Attente -and -not (Test-Path $fin); $t += 10) { Start-Sleep 10 }
Get-Content (Join-Path $sortie "journal.txt") -ErrorAction SilentlyContinue
if (-not (Test-Path $fin)) {
  $ids = @(Bacs)
  foreach ($id in $ids) { & wsb stop --id $id | Out-Null }
  throw "pas fini en $Attente s : Sandbox arrêtée ($($ids.Count) par wsb stop) ; voir sortie\journal.txt et sortie\ecrans\*.etapes.txt"
}
if (($Parcours -or $Coffre) -and -not (Select-String (Join-Path $sortie "journal.txt") -Pattern 'RESULTAT \d+ OK, 0 ECHEC' -Quiet)) { throw "le parcours a échoué : voir sortie\journal.txt et ses images" }
