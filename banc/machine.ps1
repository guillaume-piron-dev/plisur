# Essai sur une vraie machine Debian 13 avec systemd (constat C9), dans une machine Hyper-V jetable du poste.
# Prérequis : Hyper-V (membre du groupe « Administrateurs Hyper-V »), Docker, `cargo xtask paquets` lancé avant (le
# .deb et age_essai sont repris de ses volumes), l'image cloud Debian 13 convertie en VHDX (somme SHA-512 vérifiée), et
# un client SSH post-quantique : celui de Windows (OpenSSH 9.5) ne peut pas se connecter à un serveur Plisur, même pour
# l'administrer (constat C13) ; ici, OpenSSH 10.4 de Microsoft (PowerShell/Win32-OpenSSH, signé, empreinte vérifiée).
# Crée la machine si elle n'existe pas (jamais n'en supprime), y copie le paquet et les essais, lance l'essai choisi
# en root (par défaut banc/essais/essai_machine.sh), et range le résultat dans banc/resultats/machine/. -Ancien (ou
# -Fichier) : un fichier copié dans /pa, le .deb d'une version précédente pour l'essai de mise à jour
# (essai_mise_a_jour.sh) ou l'image du serveur (docker save) pour essai_machine_conteneur.sh. La machine est
# arrêtée à la fin : une machine allumée pèse sur le poste (CLAUDE.md, charge du poste).
param(
    [string]$Nom = "plisur-c9",
    [string]$Dossier = "$env:USERPROFILE\cibles\vm",
    [string]$Image = "$env:USERPROFILE\cibles\vm\debian13.vhdx",
    [string]$Ssh = "$env:USERPROFILE\cibles\outils\openssh-10.4\OpenSSH-Win64",
    [string]$Essai = "essai_machine.sh",
    [int]$Attendues = 14,
    [Alias("Fichier")][string]$Ancien = "",
    # Un .deb ou .rpm donné (téléchargé d'une version, par exemple), au lieu de celui de `cargo xtask paquets`.
    [string]$Paquet = "",
    # debian ou fedora : groupe d'administration (sudo, wheel) et paquet copié (.deb, .rpm).
    [ValidateSet("debian", "fedora")][string]$Famille = "debian"
)
$ErrorActionPreference = "Stop"
$admin = if ($Famille -eq "fedora") { "wheel" } else { "sudo" }
$motif = if ($Famille -eq "fedora") { "plisur-*.x86_64.rpm" } else { "plisur_*_amd64.deb" }
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$cle = Join-Path $Dossier "cle_vm"
$connus = Join-Path $Dossier "known_hosts_$Nom"
$o = "-i `"$cle`" -o UserKnownHostsFile=`"$connus`" -o StrictHostKeyChecking=accept-new -o BatchMode=yes -o LogLevel=ERROR"
function Distant([string]$ip, [string]$commande) {
    cmd /c "`"$Ssh\ssh.exe`" $o essai@$ip `"$commande`" 2>&1"
}

if (-not (Get-VM -Name $Nom -ErrorAction SilentlyContinue)) {
    if (-not (Test-Path $cle)) { ssh-keygen -q -t ed25519 -N '""' -C "essai-$Nom" -f $cle | Out-Null }
    $pub = (Get-Content "$cle.pub" -Raw).Trim()
    $graine = Join-Path $Dossier "graine_$Nom"
    New-Item -ItemType Directory -Force $graine | Out-Null
    $ud = "#cloud-config`nhostname: $Nom`nusers:`n  - name: essai`n    groups: $admin`n    sudo: `"ALL=(ALL) NOPASSWD:ALL`"`n    shell: /bin/bash`n    ssh_authorized_keys:`n      - $pub`npackage_update: true`n# hyperv-daemons : la machine donne son adresse à Hyper-V (Get-VMNetworkAdapter).`npackages:`n  - hyperv-daemons`n"
    [IO.File]::WriteAllText("$graine\user-data", $ud, (New-Object Text.UTF8Encoding $false))
    [IO.File]::WriteAllText("$graine\meta-data", "instance-id: $Nom-1`nlocal-hostname: $Nom`n", (New-Object Text.UTF8Encoding $false))
    $ErrorActionPreference = "Continue"
    docker run --rm --network bridge -v "${graine}:/g" debian:13 sh -c "apt-get update -qq > /dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq genisoimage > /dev/null && genisoimage -quiet -output /g/graine.iso -volid cidata -joliet -rock /g/user-data /g/meta-data" 2>&1 | Out-Null
    $ErrorActionPreference = "Stop"
    $disque = Join-Path $Dossier "$Nom.vhdx"
    Copy-Item $Image $disque
    Resize-VHD -Path $disque -SizeBytes 8GB
    New-VM -Name $Nom -Generation 2 -MemoryStartupBytes 2GB -VHDPath $disque -SwitchName "Default Switch" | Out-Null
    Set-VMFirmware -VMName $Nom -SecureBootTemplate MicrosoftUEFICertificateAuthority
    Set-VMProcessor -VMName $Nom -Count 2
    Set-VMMemory -VMName $Nom -DynamicMemoryEnabled $false
    Add-VMDvdDrive -VMName $Nom -Path "$graine\graine.iso"
    Set-VM -Name $Nom -AutomaticCheckpointsEnabled $false -Notes "Essai Plisur (banc/machine.ps1) ; jetable"
    Write-Output "machine $Nom créée depuis $Image (l'image d'origine reste intacte)"
}
if ((Get-VM -Name $Nom).State -ne "Running") { Start-VM -Name $Nom }
$ip = $null
# L'adresse est donnée par la machine (hyperv-daemons) ; sinon, au bout de deux minutes, par la table de voisinage du
# commutateur, d'après l'adresse matérielle (Debian 11 : hyperv-daemons ne s'installe plus, dépôt de sécurité vidé).
for ($i = 0; $i -lt 120 -and -not $ip; $i++) {
    Start-Sleep 5
    # Relue à chaque tour : une machine neuve n'a son adresse matérielle qu'une fois démarrée.
    $mac = ((Get-VMNetworkAdapter -VMName $Nom).MacAddress -replace '(..)(?!$)', '$1-')
    $ip = (Get-VMNetworkAdapter -VMName $Nom).IPAddresses | Where-Object { $_ -match '^\d+\.\d+\.\d+\.\d+$' } | Select-Object -First 1
    if (-not $ip -and $i -ge 24) {
        $ip = Get-NetNeighbor -LinkLayerAddress $mac -AddressFamily IPv4 -ErrorAction SilentlyContinue |
            Where-Object { $_.State -ne 'Unreachable' } | Select-Object -ExpandProperty IPAddress -First 1
    }
}
if (-not $ip) { throw "pas d'adresse IP pour $Nom au bout de 10 minutes" }
Write-Output "adresse de $Nom : $ip"
for ($i = 0; $i -lt 30; $i++) { Distant $ip "cloud-init status --wait > /dev/null 2>&1; true" | Out-Null; if ($LASTEXITCODE -eq 0) { break }; Start-Sleep 5 }

# Le paquet et age_essai, repris des volumes de cargo xtask paquets.
$depot = Join-Path $Dossier "depot_$Nom"
New-Item -ItemType Directory -Force $depot | Out-Null
docker run --rm -v plisur_xtask_paquets:/p:ro -v plisur_xtask_bin:/b:ro -v "${depot}:/o" debian:13 sh -c "cp /p/$motif /b/age_essai /o/" 2>&1 | Out-Null
# Comptes Plisur seulement après ssh installer : l'administrateur garde l'accès par le groupe sudo (bloc « Match Group »).
Distant $ip "grep -qx 'AllowGroups plisur-comptes $admin' /etc/ssh/sshd_config || echo 'AllowGroups plisur-comptes $admin' | sudo tee -a /etc/ssh/sshd_config > /dev/null; sudo usermod -p '*' essai; sudo mkdir -p /p /pa /b /e /r; sudo chown essai /p /pa /b /e /r; rm -f /p/* /pa/* /b/* /e/* /r/*" | Out-Null
if ($Paquet) { Remove-Item (Join-Path $depot $motif); Copy-Item (Resolve-Path $Paquet) $depot }
$deb = Get-ChildItem $depot -Filter $motif | Select-Object -First 1
cmd /c "`"$Ssh\scp.exe`" $o `"$($deb.FullName)`" essai@${ip}:/p/ && `"$Ssh\scp.exe`" $o `"$depot\age_essai`" essai@${ip}:/b/ && `"$Ssh\scp.exe`" $o `"$ici\essais\essai_paquet_systemd.sh`" `"$ici\essais\essai_machine.sh`" `"$ici\essais\essai_mise_a_jour.sh`" `"$ici\essais\essai_machine_ancien.sh`" `"$ici\essais\essai_machine_fedora.sh`" `"$ici\essais\essai_machine_conteneur.sh`" `"$ici\essais\essai_conteneur_preparer.sh`" `"$ici\essais\essai_machine_wayland.sh`" `"$ici\essais\essai_guide_admin.sh`" `"$ici\essais\essai_machine_fedora_port.sh`" `"$ici\..\docs\guides\guide_administrateur.md`" `"$ici\..\docs\guides\guide_partenaire.md`" essai@${ip}:/e/ 2>&1" | Out-Null
if ($Ancien) { cmd /c "`"$Ssh\scp.exe`" $o `"$Ancien`" essai@${ip}:/pa/ 2>&1" | Out-Null }

$resultats = Join-Path $ici "resultats\machine"
New-Item -ItemType Directory -Force $resultats | Out-Null
$journal = Join-Path $resultats "$Nom`_$(Get-Date -Format yyyy-MM-dd_HH-mm).log"
Distant $ip "chmod 0755 /b/age_essai; sudo sh /e/$Essai" | Tee-Object -FilePath $journal
# Après l'essai (ssh installer compris), l'administrateur se reconnecte-t-il ? (constat C14)
$retour = Distant $ip "echo reconnecte"
$verdict = if (($retour -join '') -match 'reconnecte') { "OK" } else { "ECHEC" }
"VERIF administrateur_garde_l_acces $verdict $(($retour -join ' ').Trim())" | Tee-Object -FilePath $journal -Append
# Captures d'écran de l'essai, s'il en a fait (/r) : rangées dans banc/resultats/machine/<machine>/.
# Le nombre seul : si la connexion échoue, son message (et l'adresse) ne doit pas passer pour un nombre.
$lu = Distant $ip "ls /r 2> /dev/null | wc -l"
$n_captures = if ($LASTEXITCODE -eq 0 -and "$($lu | Select-Object -Last 1)".Trim() -match '^\d{1,6}$') { [int]$Matches[0] } else { 0 }
if ($n_captures -gt 0) {
    $captures = Join-Path $resultats $Nom
    New-Item -ItemType Directory -Force $captures | Out-Null
    cmd /c "`"$Ssh\scp.exe`" $o `"essai@${ip}:/r/*`" `"$captures`" 2>&1" | Out-Null
    Write-Output "captures de l'essai dans $captures"
}
$ok = (Select-String -Path $journal -Pattern '^VERIF .* OK').Count
$ko = (Select-String -Path $journal -Pattern '^VERIF .* ECHEC').Count
# Environnement de la machine, pour le tableau des versions essayées (doc 19 § 7) : repris par cargo xtask versions.
# Seulement après un essai entièrement réussi : un environnement où l'essai a échoué n'est pas « essayé ».
$env_ligne = Select-String -Path $journal -Pattern '^ENV ' | Select-Object -First 1
if ($env_ligne -and $ko -eq 0 -and $ok -eq $Attendues) {
    $versions = Join-Path $ici "resultats\versions"
    New-Item -ItemType Directory -Force $versions | Out-Null
    $ligne = $env_ligne.Line.Substring(4).TrimEnd(';')
    $dist = ([regex]::Match($ligne, 'distribution=([^;]*)').Groups[1].Value) -replace '[^A-Za-z0-9.]', '_'
    $contenu = "date=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-dd'));$ligne`n"
    [IO.File]::WriteAllText((Join-Path $versions "machine_$dist.txt"), $contenu, (New-Object Text.UTF8Encoding $false))
}
Stop-VM -Name $Nom
Write-Output "machine $Nom ($Essai) : $ok réussies, $ko en échec, $Attendues attendues ; résultat dans $journal ; machine arrêtée"
if ($ko -ne 0 -or $ok -ne $Attendues) { exit 1 }