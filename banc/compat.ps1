# Essais de compatibilité des clients SFTP avec un vrai serveur Plisur (lot 1.8, docs/17_compatibilite_clients.md).
# Serveur : image du banc, configuration d'OpenSSH produite par plisur-admin, plisur-sftp enfermé, publié sur
# 127.0.0.1:2223 seulement. Clients Linux : image plisur-clients (paquets de Debian trixie). Client Windows : WinSCP
# portable dans banc\outils\winscp (hors dépôt, version et empreinte vérifiées par Obtenir-WinSCP), lancé avec
# /ini=nul : rien n'est écrit dans la configuration du poste. Chaque client dépose un fichier différent ; le serveur
# déchiffre ensuite chaque dépôt et le compare à l'original. Résultats : banc\resultats\compat\resultats.txt.
# Prérequis : plisur-admin, plisur-sftp et age_essai compilés en release dans banc\resultats\facteur ; image
# plisur-banc:local construite.
param([switch]$SansWindows)
# Continue : sous PowerShell 5.1, la sortie d'erreur d'un programme externe redirigée (2>&1) deviendrait une erreur
# bloquante ; les codes de retour sont contrôlés un par un (Lancer-Docker, WinSCP).
$ErrorActionPreference = 'Continue'
$Banc = $PSScriptRoot
$R = Join-Path $Banc 'resultats\compat'
$K = Join-Path $R 'cles'
$Nom = 'plisur_compat'
$Port = 2223
$WinScpVersion = '6.7.2'
$WinScpSha256 = '003abeb70e01674b3b817e0df748f5d431950cdc05c69f93908fa6ad5a716fd9'  # WinSCP-6.7.2-ReadMe.txt
$WinScp = Join-Path $Banc 'outils\winscp'
$WinOpenSSH = Join-Path $Banc 'outils\openssh'

function Lancer-Docker { & docker.exe @args; if ($LASTEXITCODE -ne 0) { throw "docker $($args[0]) a échoué ($LASTEXITCODE)" } }

function Nouveau-Fichier([string]$Chemin, [int]$Taille, [string]$Attendus) {
    $o = New-Object byte[] $Taille
    (New-Object Security.Cryptography.RNGCryptoServiceProvider).GetBytes($o)
    [IO.File]::WriteAllBytes($Chemin, $o)
    $h = (Get-FileHash -Algorithm SHA256 $Chemin).Hash.ToLower()
    Add-Content -Encoding ASCII $Attendus "$(Split-Path -Leaf $Chemin) $h"
}

# Télécharge WinSCP portable depuis le miroir officiel (winscp.net renvoie vers SourceForge), vérifie l'empreinte publiée et la signature Authenticode.
function Obtenir-WinSCP {
    if (Test-Path (Join-Path $WinScp 'WinSCP.com')) { return }
    New-Item -ItemType Directory -Force -Path $WinScp | Out-Null
    $zip = Join-Path $WinScp "WinSCP-$WinScpVersion-Portable.zip"
    # Agent « Wget » : SourceForge sert sinon une page HTML à redirection en JavaScript ; l'empreinte reste le juge.
    if (-not (Test-Path $zip)) { Invoke-WebRequest -UseBasicParsing -UserAgent 'Wget/1.21.4' -Uri "https://downloads.sourceforge.net/project/winscp/WinSCP/$WinScpVersion/WinSCP-$WinScpVersion-Portable.zip" -OutFile $zip }
    $h = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
    if ($h -ne $WinScpSha256) { Remove-Item $zip; throw "WinSCP : empreinte inattendue ($h)" }
    Expand-Archive -Path $zip -DestinationPath $WinScp -Force
    foreach ($f in 'WinSCP.exe', 'WinSCP.com') {
        $s = Get-AuthenticodeSignature (Join-Path $WinScp $f)
        if ($s.Status -ne 'Valid') { throw "WinSCP : signature de $f invalide ($($s.Status))" }
    }
}

# OpenSSH pour Windows : celui livré avec Windows, ou la version récente de Microsoft (GitHub, dans banc\outils\openssh,
# hors dépôt). La clé est recopiée dans %TEMP% avec un droit de lecture pour le seul utilisateur (sinon OpenSSH pour
# Windows la refuse), puis effacée.
function Essai-OpenSSHWindows([string]$Dossier, [string]$Libelle, [string]$NomFichier) {
    $sftpw = Join-Path $Dossier 'sftp.exe'
    if (-not (Test-Path $sftpw)) { return "COMPAT $Libelle|absent|NON ESSAYE|$Dossier" }
    $v = ((& (Join-Path $Dossier 'ssh.exe') -V 2>&1) | ForEach-Object { "$_" }) -join ' '
    $f = Join-Path $R $NomFichier
    Nouveau-Fichier $f 3000000 (Join-Path $R 'attendus_windows')
    $kh = Join-Path $K 'known_hosts_windows'
    "[127.0.0.1]:$Port $((Get-Content (Join-Path $K 'cle_hote.pub')).Trim())" | Set-Content -Encoding ASCII $kh
    $lot = Join-Path $R "lot_$NomFichier.txt"
    @("put ""$f"" /envoyer/cabinet/$NomFichier", 'bye') | Set-Content -Encoding ASCII $lot
    $cle = Join-Path $env:TEMP 'plisur_compat_dupont'
    Copy-Item -Force (Join-Path $K 'dupont') $cle
    & icacls.exe $cle /inheritance:r /grant:r "$($env:USERNAME):(R)" | Out-Null
    $out = Join-Path $R "$NomFichier.out"
    & $sftpw -v -b $lot -i $cle -P $Port -o IdentitiesOnly=yes -o BatchMode=yes -o "UserKnownHostsFile=$kh" `
        -o StrictHostKeyChecking=yes dupont@127.0.0.1 > $out 2>&1
    $code = $LASTEXITCODE
    & icacls.exe $cle /grant:r "$($env:USERNAME):(F)" | Out-Null
    Remove-Item -Force $cle
    $kex = (Select-String -Path $out -Pattern 'kex: algorithm: \S+' | Select-Object -First 1).Matches.Value
    if ($code -eq 0) { return "COMPAT $Libelle|$v|OK|$kex" }
    $raison = (Select-String -Path $out -Pattern 'Unable to negotiate|Permission denied|no matching' | Select-Object -First 1).Line
    if (-not $raison) { $raison = (Get-Content $out | Select-Object -Last 1) }
    return "COMPAT $Libelle|$v|ECHEC|$($raison.Substring(0, [Math]::Min(110, $raison.Length)))"
}

New-Item -ItemType Directory -Force -Path $K | Out-Null
Get-ChildItem $R -File -ErrorAction SilentlyContinue | Remove-Item -Force
Get-ChildItem $K -File -ErrorAction SilentlyContinue | Remove-Item -Force
Lancer-Docker build -q -t plisur-clients:local -f (Join-Path $Banc 'image\Dockerfile.clients') (Join-Path $Banc 'image') | Out-Null
& docker.exe rm -f $Nom 2>$null | Out-Null
Lancer-Docker run -d --name $Nom -p "127.0.0.1:${Port}:22" -v "${Banc}\resultats\facteur:/b:ro" `
    -v "${Banc}\essais:/e:ro" -v "${K}:/k" plisur-banc:local sh /e/serveur_compat.sh | Out-Null
$lignes = @()
try {
    $t = 0
    while (-not (Test-Path (Join-Path $K 'pret'))) {
        Start-Sleep -Seconds 1; $t++
        if ($t -gt 60) { throw "serveur pas prêt : $(& docker.exe logs $Nom 2>&1)" }
    }
    $lignes += "SERVEUR $(& docker.exe exec $Nom sh -c 'ssh -V 2>&1') ; échanges de clés acceptés : $((Get-Content (Join-Path $K 'kex_serveur')).Trim())"
    $lignes += & docker.exe run --rm --network "container:$Nom" -v "${K}:/k:ro" -v "${R}:/r" -v "${Banc}\essais:/e:ro" -v "${Banc}\outils:/o:ro" `
        plisur-clients:local sh /e/clients_compat.sh 2>&1 | ForEach-Object { "$_" }

    if (-not $SansWindows) {
        Obtenir-WinSCP
        $com = Join-Path $WinScp 'WinSCP.com'
        $v = "WinSCP $((Get-Item (Join-Path $WinScp 'WinSCP.exe')).VersionInfo.ProductVersion)"
        $ppk = Join-Path $K 'dupont.ppk'
        & $com /keygen (Join-Path $K 'dupont') "/output=$ppk" | Out-Null
        $emp = (Get-Content (Join-Path $K 'empreinte_hote')).Trim() -replace '^SHA256:', ''
        $att = Join-Path $R 'attendus_windows'
        $f1 = Join-Path $R 'winscp.bin'; $f2 = Join-Path $R 'winscp_petit.bin'
        Nouveau-Fichier $f1 3000000 $att
        Nouveau-Fichier $f2 50000 $att
        $script = Join-Path $R 'winscp_script.txt'
        @("open sftp://dupont@127.0.0.1:$Port/ -privatekey=""$ppk"" -hostkey=""ssh-ed25519 255 $emp"" -timeout=20",
          "put ""$f1"" /envoyer/cabinet/",
          "put ""$f2"" /envoyer/cabinet/",
          "exit") | Set-Content -Encoding UTF8 $script
        $log = Join-Path $R 'winscp.log'
        & $com /ini=nul "/log=$log" /loglevel=0 "/script=$script" > (Join-Path $R 'winscp.out') 2>&1
        $code = $LASTEXITCODE
        $kex = (Select-String -Path $log -Pattern 'Doing .* key exchange' -ErrorAction SilentlyContinue | Select-Object -First 1).Line
        if ($code -eq 0) { $lignes += "COMPAT WinSCP (réglages par défaut)|$v|OK|$($kex -replace '^.*?\] ', '')" }
        else { $lignes += "COMPAT WinSCP (réglages par défaut)|$v|ECHEC|$((Get-Content (Join-Path $R 'winscp.out') | Select-Object -Last 2) -join ' ')" }
    }
    if (-not $SansWindows) {
        $lignes += Essai-OpenSSHWindows (Join-Path $env:WINDIR 'System32\OpenSSH') 'OpenSSH livré avec Windows (sftp.exe)' 'windows_openssh.bin'
        $lignes += Essai-OpenSSHWindows (Join-Path $WinOpenSSH 'OpenSSH-Win64') 'OpenSSH de Microsoft, version GitHub (sftp.exe)' 'windows_openssh_recent.bin'
    }
    $lignes += & docker.exe exec $Nom sh /e/verifier_compat.sh 2>&1 | ForEach-Object { "$_" }
} finally {
    & docker.exe rm -f $Nom 2>$null | Out-Null
}

# Chaque fichier envoyé doit se retrouver déchiffré à l'identique, avec la même empreinte dans le manifeste.
$depots = @{}
foreach ($l in $lignes) { if ($l -match '^DEPOT (\S+) (\S+) (\S+)$') { $depots[$Matches[1]] = @($Matches[2], $Matches[3]) } }
foreach ($fichier in 'attendus_linux', 'attendus_windows') {
    $p = Join-Path $R $fichier
    if (-not (Test-Path $p)) { continue }
    foreach ($a in Get-Content $p) {
        $n, $h = $a -split ' '
        if (-not $depots.ContainsKey($n)) { $lignes += "IDENTIQUE $n NON (aucun dépôt)" }
        elseif ($depots[$n][0] -eq $h -and $depots[$n][1] -eq $h) { $lignes += "IDENTIQUE $n OUI" }
        else { $lignes += "IDENTIQUE $n NON (empreinte différente)" }
    }
}
$lignes | Set-Content -Encoding UTF8 (Join-Path $R 'resultats.txt')
$lignes
