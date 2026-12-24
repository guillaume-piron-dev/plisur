# banc.ps1 - banc de test Plisur (lot 1.1, docs/08).
# Usage : .\banc\banc.ps1 construire | demarrer | essayer | journal | arreter
# Le banc écoute seulement sur 127.0.0.1:2222. Les clés d'essai restent dans banc\cles_essai (non versionné).
param([Parameter(Mandatory)][ValidateSet('construire','demarrer','essayer','journal','arreter')][string]$Action)

$ErrorActionPreference = 'Stop'
$Image = 'plisur-banc:local'
$Nom = 'plisur_banc'
$Banc = $PSScriptRoot
$Cles = Join-Path $Banc 'cles_essai'
$Resultats = Join-Path $Banc 'resultats'

function Lancer-Docker { & docker.exe @args; if ($LASTEXITCODE -ne 0) { throw "docker $($args[0]) a échoué ($LASTEXITCODE)" } }

function Generer-Cles {
    New-Item -ItemType Directory -Force $Cles | Out-Null
    Lancer-Docker run --rm --network none -v "${Cles}:/k" -v "${Banc}\essais:/e:ro" $Image sh /e/generer_cles.sh
    # Clés privées lisibles par l'utilisateur seul (OpenSSH pour Windows refuse sinon).
    Get-ChildItem $Cles -File | Where-Object { $_.Extension -eq '' -and $_.Name -ne 'known_hosts' } | ForEach-Object {
        & icacls $_.FullName /inheritance:r /grant:r "${env:USERNAME}:(R,W)" | Out-Null
    }
}

switch ($Action) {
    'construire' { Lancer-Docker build --pull=false -t $Image (Join-Path $Banc 'image') }
    'demarrer' {
        Generer-Cles
        Lancer-Docker run -d --rm --name $Nom -p 127.0.0.1:2222:22 `
            --cap-drop ALL --cap-add CHOWN --cap-add SETUID --cap-add SETGID --cap-add SYS_CHROOT `
            --cap-add NET_BIND_SERVICE --cap-add KILL --cap-add AUDIT_WRITE `
            --security-opt no-new-privileges --pids-limit 256 --memory 256m `
            -v "${Cles}:/banc/cles:ro" $Image | Out-Null
        Start-Sleep -Seconds 2
        $ErrorActionPreference = 'Continue'
        & docker logs $Nom 2>&1 | ForEach-Object { "$_" }
    }
    'essayer' {
        $ErrorActionPreference = 'Continue'
        New-Item -ItemType Directory -Force $Resultats | Out-Null
        $horodatage = Get-Date -Format 'yyyy-MM-dd_HH-mm-ss'
        $sortie = Join-Path $Resultats "essai_$horodatage.txt"
        $lignes = @()

        # Client Linux : OpenSSH 10.0, même réseau que le banc.
        $lignes += & docker run --rm --network "container:$Nom" --cap-drop ALL --cap-add CHOWN --cap-add DAC_OVERRIDE `
            --cap-add FOWNER --security-opt no-new-privileges `
            -v "${Cles}:/banc/cles:ro" -v "${Resultats}:/banc/resultats" -v "${Banc}\essais:/e:ro" `
            $Image sh /e/client_linux.sh 2>&1 | ForEach-Object { "$_" }

        # Compte verrouillé (« ! ») refusé même par clé, avec UsePAM no ; l'état est remis à la fin du script.
        & docker cp (Join-Path $Banc 'essais\compte_verrouille.sh') "${Nom}:/tmp/compte_verrouille.sh" 2>&1 | Out-Null
        $lignes += & docker exec $Nom sh -c 'sh /tmp/compte_verrouille.sh; rm -f /tmp/compte_verrouille.sh' 2>&1 | ForEach-Object { "$_" }

        # Client Windows : OpenSSH pour Windows livré avec le système, tel que l'ont les utilisateurs.
        $lot = Join-Path $Resultats 'lot_windows.txt'
        $fichier = Join-Path $Resultats 'depuis_windows.txt'
        "essai du banc $horodatage" | Set-Content -Encoding ascii $fichier
        "pwd`ncd depot`nput `"$fichier`" depuis_windows.txt`nls -l`nbye" | Set-Content -Encoding ascii $lot
        $journal = Join-Path $Resultats 'windows_essai_alice.log'
        $lignes += "client: $((& ssh -V 2>&1 | ForEach-Object { "$_" }) -join ' ')"
        & sftp -vv -b $lot -P 2222 -i (Join-Path $Cles 'essai_alice') -o IdentitiesOnly=yes -o BatchMode=yes `
            -o "UserKnownHostsFile=$(Join-Path $Cles 'known_hosts')" -o StrictHostKeyChecking=yes `
            essai_alice@127.0.0.1 2>&1 | ForEach-Object { "$_" } | Set-Content -Encoding utf8 $journal
        $code = $LASTEXITCODE
        $texte = Get-Content -Raw $journal
        $kex = ([regex]::Match($texte, 'kex: algorithm: (\S+)')).Groups[1].Value
        $etat = { param($ok) if ($ok) { 'OK' } else { 'ECHEC' } }
        $lignes += "VERIF windows_kex_strict_terrapin $(& $etat ($texte -match 'kex-strict-c-v00@openssh.com')) client annonce kex-strict"
        $pq = @(& ssh -Q kex 2>$null | Where-Object { $_ -match '^(mlkem768x25519|sntrup761x25519)' })
        if ($pq.Count -gt 0) {
            # Client Windows avec post-quantique : il doit passer.
            $lignes += "VERIF windows_connexion_alice $(& $etat ($code -eq 0)) code $code"
            $lignes += "VERIF windows_kex_post_quantique $(& $etat ($kex -match '^(mlkem768x25519|sntrup761x25519)')) $kex"
            $lignes += "VERIF windows_depot_fichier $(& $etat ($texte -match 'depuis_windows.txt')) fichier visible après put"
        } else {
            # Client Windows sans post-quantique (cas de Windows 11 au 21/12/2026, doc 11 C2) : il doit être refusé.
            $lignes += "VERIF windows_sans_pq_refuse $(& $etat ($code -ne 0 -and $texte -match 'no matching key exchange method')) client sans post-quantique, code $code"
        }

        $lignes | Set-Content -Encoding utf8 $sortie
        $lignes
        $ok = @($lignes | Where-Object { $_ -match '^VERIF \S+ OK' }).Count
        $ko = @($lignes | Where-Object { $_ -match '^VERIF \S+ ECHEC' }).Count
        "Bilan : $ok OK, $ko ECHEC. Détail : $sortie"
    }
    'journal' { $ErrorActionPreference = 'Continue'; & docker logs $Nom 2>&1 | ForEach-Object { "$_" } }
    'arreter' { Lancer-Docker stop $Nom | Out-Null; "banc arrêté (conteneur supprimé par --rm)" }
}
