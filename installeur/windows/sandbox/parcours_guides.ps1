# Le parcours des guides sur un Windows neuf : un serveur Plisur neuf en conteneur
# sur cet hôte (conteneur/lisez_moi.md) et Windows Sandbox, avec réseau, qui joue le destinataire (installe Plisur,
# crée son identité, reçoit) et le partenaire (WinSCP, clé Ed25519, dépôt par le script du guide), en suivant
# docs/guides seuls ; cet hôte joue l'administrateur (comptes, relation, empreinte remise par un autre chemin).
# Prérequis : Windows 11 Pro, « Windows Sandbox » activée, Docker, l'image construite
# (docker build -f conteneur/Dockerfile -t plisur-serveur .), un MSI de Plisur, WinSCP portable (zip, 6.5 ou plus).
# Usage : installeur\windows\sandbox\parcours_guides.ps1 -Msi <Plisur.msi> -WinSCP <WinSCP-x-Portable.zip>
#         [-OpenSSH <OpenSSH-Win64-x.zip>] [-Age <age-vX-windows-amd64.zip>] [-Travail <dossier neuf>]
#         [-Image plisur-serveur] [-Port 2022] [-Garder]
# -OpenSSH : l'OpenSSH de GitHub, pour créer la clé du partenaire là où Windows n'a pas son client OpenSSH (Sandbox).
# -Age : age pour Windows, pour ouvrir un dépôt sans Plisur, avec le kit (guide du destinataire, « sans Plisur »).
# Résultat : <Travail>\sortie\journal.txt (Sandbox, lignes VERIF), hote.txt (administrateur), images du client.
# Le conteneur et ses volumes, nommés pour cet essai, sont retirés à la fin, sauf avec -Garder.
param([Parameter(Mandatory)][string]$Msi, [Parameter(Mandatory)][string]$WinSCP, [string]$OpenSSH = "", [string]$Age = "",
      [string]$Travail = "",
      [string]$Image = "plisur-serveur", [int]$Port = 2022, [switch]$Garder)
$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8   # sorties de docker en UTF-8 (sinon « é » devient deux caractères)
if ($Travail -eq "") { $Travail = Join-Path $env:TEMP ("plisur_guides_" + (Get-Date -Format "yyyyMMdd_HHmmss")) }
if (Test-Path $Travail) { throw "$Travail existe déjà : donnez un dossier neuf" }
$entree = Join-Path $Travail "entree"; $E = Join-Path $Travail "echange"; $sortie = Join-Path $Travail "sortie"
New-Item -ItemType Directory -Force $entree, $E, $sortie | Out-Null
Copy-Item (Resolve-Path $Msi), (Resolve-Path $WinSCP) $entree
if ($OpenSSH -ne "") { Copy-Item (Resolve-Path $OpenSSH) $entree }
if ($Age -ne "") { Copy-Item (Resolve-Path $Age) $entree }
foreach ($f in "dedans_guides.ps1", "capture_onglet.ps1", "relais.cs") { Copy-Item (Join-Path $PSScriptRoot $f) $entree }
$octets = New-Object byte[] 300000; (New-Object Random 2612).NextBytes($octets)
[IO.File]::WriteAllBytes((Join-Path $entree "facture-fournisseur-2026-12.pdf"), $octets)
$J = Join-Path $sortie "hote.txt"
function Note([string]$t) { "$(Get-Date -Format s) $t" | Out-File -Append -Encoding utf8 $J }
function Attendre([string]$f, [int]$max) { $t = 0; while (-not (Test-Path $f) -and $t -lt $max) { Start-Sleep 3; $t += 3 }; Test-Path $f }
$nom = "plisur_guides_" + (Get-Date -Format "HHmmss")
function Admin([string]$commande) { $r = cmd /c "docker exec $nom $commande 2>&1"; Note "$commande -> code $LASTEXITCODE ; $(($r | Select-Object -First 4) -join ' | ')" }

# L'administrateur lance le serveur (conteneur/lisez_moi.md : dix capacités, quatre volumes ; port de l'hôte $Port).
$caps = "--cap-drop ALL --security-opt no-new-privileges --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER --cap-add FSETID --cap-add SETUID --cap-add SETGID --cap-add SYS_CHROOT --cap-add NET_BIND_SERVICE --cap-add KILL --cap-add AUDIT_WRITE"
$volumes = "ssh", "config", "comptes", "journal" | ForEach-Object { "${nom}_$_" }
$vol = "-v $($volumes[0]):/etc/ssh -v $($volumes[1]):/etc/plisur -v $($volumes[2]):/srv/plisur -v $($volumes[3]):/var/lib/plisur"
$r = cmd /c "docker run -d --name $nom -p ${Port}:22 $caps $vol $Image 2>&1"
Note "docker run ($nom) : code $LASTEXITCODE ; $r"
$t = 0; do { Start-Sleep 3; $t += 3; $logs = (cmd /c "docker logs $nom 2>&1") -join "`n" } while ($logs -notmatch 'OpenSSH d.{1,2}marr' -and $t -lt 120)  # « é » lu par cmd selon la page de code : un ou deux caractères
$emp = ([regex]::Match($logs, 'SHA256:[A-Za-z0-9+/=]+')).Value
Note "serveur démarré en $t s ; empreinte (docker logs) $emp"
for ($t = 0; $t -lt 30; $t += 2) {
  $cle = cmd /c "docker exec $nom cat /etc/plisur/facteur/cle_accuses.pub 2>&1"
  if ("$cle" -match '^plisur-accuses') { break }; Start-Sleep 2
}
$cle | Set-Content -Encoding ascii (Join-Path $E "cle_accuses.pub")
"port=$Port`nempreinte=$emp" | Set-Content -Encoding ascii (Join-Path $E "serveur.txt")

$wsb = Join-Path $Travail "plisur.wsb"
@"
<Configuration>
  <VGpu>Disable</VGpu>
  <Networking>Default</Networking>
  <MemoryInMB>4096</MemoryInMB>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <PrinterRedirection>Disable</PrinterRedirection>
  <MappedFolders>
    <MappedFolder><HostFolder>$entree</HostFolder><SandboxFolder>C:\entree</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$E</HostFolder><SandboxFolder>C:\echange</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$sortie</HostFolder><SandboxFolder>C:\sortie</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\entree\dedans_guides.ps1</Command></LogonCommand>
</Configuration>
"@ | Set-Content -Encoding utf8 $wsb
Start-Process $wsb
Note "Windows Sandbox lancée"

# Le relais (relais.cs) : l'hôte sort vers la Sandbox, son pare-feu n'est pas touché.
$relaisHote = $null
if (Attendre (Join-Path $E "relais_sandbox.txt") 600) {
  $ip = (Get-Content (Join-Path $E "relais_sandbox.txt") -TotalCount 1).Trim()
  if ($ip -match '^\d{1,3}(\.\d{1,3}){3}$') {
    $cmd = "Add-Type -TypeDefinition (Get-Content -Raw '$(Join-Path $entree 'relais.cs')'); [Relais]::CoteHote('$ip', 2299, 2300, $Port)"
    $relaisHote = Start-Process powershell.exe -WindowStyle Hidden -ArgumentList "-NoProfile", "-Command", $cmd -PassThru
    Note "relais de l'hôte vers ${ip}:2299 (processus $($relaisHote.Id))"
  } else { Note "adresse de la Sandbox illisible : $ip" }
} else { Note "la Sandbox n'a pas ouvert de relais" }

# Les clés remises par le destinataire et le partenaire ; l'administrateur crée les comptes (guide admin § 6).
if (-not (Attendre (Join-Path $E "sandbox_pret.txt") 900)) { Note "la Sandbox n'a jamais remis ses clés" }
else {
  foreach ($f in "atelier.pub", "cabinet_ssh.pub", "cabinet_age.pub") { cmd /c "docker cp `"$(Join-Path $E $f)`" ${nom}:/tmp/$f 2>&1" | Out-Null }
  Admin "plisur-admin compte creer atelier --cle-ssh /tmp/atelier.pub"
  Admin "plisur-admin compte creer cabinet --cle-ssh /tmp/cabinet_ssh.pub --reception --destinataires /tmp/cabinet_age.pub"
  # Guide administrateur, « Changer la clé SSH d'un compte » : une ligne « ssh-ed25519 <clé> plisur:<compte> ». Ici
  # ajoutée à celle du client Plisur, pour que cabinet prenne /recus avec WinSCP (guide du destinataire, § 9).
  if (Test-Path (Join-Path $E "cabinet_sftp.pub")) {
    $c = (Get-Content (Join-Path $E "cabinet_sftp.pub") -TotalCount 1).Split(' ')
    # Fins de ligne Unix : avec Set-Content, « cabinet\r » aurait été un autre fichier (essai du 24/12, 10 h 47).
    [IO.File]::WriteAllText((Join-Path $E "cle_cabinet_sftp.txt"), "$($c[0]) $($c[1]) plisur:cabinet`n")
    [IO.File]::WriteAllText((Join-Path $E "ajout_cle.sh"), "f=/etc/plisur/cles/cabinet; [ -z `"`$(tail -c 1 `$f)`" ] || echo >> `$f; cat /tmp/cle_cabinet_sftp.txt >> `$f; wc -l `$f`n")
    foreach ($f in "cle_cabinet_sftp.txt", "ajout_cle.sh") { cmd /c "docker cp `"$(Join-Path $E $f)`" ${nom}:/tmp/$f 2>&1" | Out-Null }
    Admin "sh /tmp/ajout_cle.sh"
  }
  Admin "plisur-admin relation ajouter atelier cabinet"
  # Un expéditeur qui a le client Plisur (mode B) : atelier3, sa clé SSH créée par le client.
  if (Test-Path (Join-Path $E "atelier3.pub")) {
    cmd /c "docker cp `"$(Join-Path $E 'atelier3.pub')`" ${nom}:/tmp/atelier3.pub 2>&1" | Out-Null
    Admin "plisur-admin compte creer atelier3 --cle-ssh /tmp/atelier3.pub --plisur"
    Admin "plisur-admin relation ajouter atelier3 cabinet"
  }
  Admin "plisur-admin ssh installer"
  # Certificats de courte durée (guide admin § 6) pour un second partenaire, atelier2 : autorite_essai.sh.
  if (Test-Path (Join-Path $E "atelier2.pub")) {
    foreach ($f in "atelier2.pub", "autorite_essai.sh") {
      $src = if ($f -like "*.sh") { Join-Path $PSScriptRoot $f } else { Join-Path $E $f }
      cmd /c "docker cp `"$src`" ${nom}:/tmp/$f 2>&1" | Out-Null
    }
    Admin "sh /tmp/autorite_essai.sh"
    cmd /c "docker cp ${nom}:/tmp/atelier2-cert.pub `"$(Join-Path $E 'atelier2-cert.pub')`" 2>&1" | Out-Null
    cmd /c "docker cp ${nom}:/tmp/expire-cert.pub `"$(Join-Path $E 'atelier2_expire-cert.pub')`" 2>&1" | Out-Null
    Note "certificats d'atelier2 remis : $(Test-Path (Join-Path $E 'atelier2-cert.pub')) ; expiré : $(Test-Path (Join-Path $E 'atelier2_expire-cert.pub'))"
  }
  "pret" | Set-Content -Encoding ascii (Join-Path $E "comptes_prets.txt")
  Note "comptes prêts"
  if (Attendre (Join-Path $E "fini_sandbox.txt") 1500) {
    $a = Get-ChildItem (Join-Path $sortie "accuses_atelier") -File -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($a) { cmd /c "docker cp `"$($a.FullName)`" ${nom}:/tmp/accuse 2>&1" | Out-Null; Admin "plisur-admin accuse verifier /tmp/accuse" }
  } else { Note "la Sandbox n'a pas fini en 25 min" }
}
Note "fin du journal du serveur : $((cmd /c "docker logs --tail 6 $nom 2>&1") -join ' | ')"
if ($relaisHote -and -not $relaisHote.HasExited) { Stop-Process -Id $relaisHote.Id -Force; Note "relais de l'hôte arrêté" }
if (-not $Garder) {
  cmd /c "docker rm -f $nom 2>&1" | Out-Null
  cmd /c "docker volume rm $($volumes -join ' ') 2>&1" | Out-Null
  Note "conteneur et volumes de l'essai retirés"
}
Note "fin"
Get-Content (Join-Path $sortie "journal.txt") -ErrorAction SilentlyContinue
