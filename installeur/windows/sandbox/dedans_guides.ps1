# Lancé à l'ouverture de Windows Sandbox par parcours_guides.ps1 : un Windows 11 neuf, avec réseau, compte WDAGUtilityAccount.
# Suit les guides seuls (docs/guides) : le destinataire installe Plisur et crée son identité, le partenaire crée sa clé
# et dépose avec WinSCP, le destinataire reçoit et vérifie. Le serveur Plisur tourne en conteneur sur l'hôte ; l'hôte
# joue l'administrateur (parcours_guides.ps1). Échanges par C:\echange ; tout ce qui est produit va dans C:\sortie.
$ErrorActionPreference = "Continue"
$S = "C:\sortie"; $E = "C:\echange"; $J = Join-Path $S "journal.txt"
function Note([string]$t) { "$(Get-Date -Format s) $t" | Out-File -Append -Encoding utf8 $J }
function Attendre([string]$f, [int]$max = 900) { $t = 0; while (-not (Test-Path $f) -and $t -lt $max) { Start-Sleep 3; $t += 3 }; Test-Path $f }
function Lancer([string]$exe, [string]$arguments, [string]$nom, [int]$delai = 120) {
  $o = Join-Path $S "$nom.out"
  $q = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -NoNewWindow -RedirectStandardOutput $o -RedirectStandardError "$o.err"
  $null = $q.Handle
  if (-not $q.WaitForExit($delai * 1000)) { Stop-Process -Id $q.Id -Force; Note "$nom : bloqué $delai s"; return 999 }
  Note ("{0} : code {1} ; {2} {3}" -f $nom, $q.ExitCode, ((Get-Content $o -TotalCount 3 -Encoding UTF8) -join ' | '), ((Get-Content "$o.err" -TotalCount 2 -Encoding UTF8) -join ' | '))
  return $q.ExitCode
}
Note "debut ; compte $env:USERNAME ; Windows $([Environment]::OSVersion.Version)"
$gw = (Get-NetRoute -DestinationPrefix 0.0.0.0/0 | Sort-Object RouteMetric | Select-Object -First 1).NextHop
Note "passerelle (l'hôte) : $gw"
# Le pare-feu de l'hôte bloque Docker sur les réseaux publics : c'est l'hôte qui vient à nous (relais.cs). Le serveur
# est alors à 127.0.0.1 dans la Sandbox ; SSH reste de bout en bout et l'empreinte se vérifie de même.
$adresse = $gw
if (Test-Path C:\entree\relais.cs) {
  New-NetFirewallRule -DisplayName "relais Plisur (essai)" -Direction Inbound -Protocol TCP -LocalPort 2299, 2300 -Action Allow | Out-Null
  $relais = "Add-Type -TypeDefinition (Get-Content -Raw C:\entree\relais.cs); [Relais]::CoteSandbox(2299, 2300, 2022)"
  Start-Process powershell.exe -WindowStyle Hidden -ArgumentList "-NoProfile", "-Command", $relais
  $ip = (Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex (Get-NetRoute -DestinationPrefix 0.0.0.0/0 | Sort-Object RouteMetric | Select-Object -First 1).InterfaceIndex).IPAddress
  Start-Sleep 5
  $ip | Set-Content -Encoding ascii "$E\relais_sandbox.txt"
  $adresse = "127.0.0.1"
  Note "relais : l'hôte se connecte à ${ip}:2299 ; serveur joint par ${adresse}:2022"
}

# --- Le destinataire : installer Plisur, créer son identité, remettre ses clés à l'administrateur (guide admin § 6)
$msi = Get-ChildItem C:\entree\Plisur-*.msi | Select-Object -First 1
$p = Start-Process msiexec.exe -ArgumentList @("/i", "`"$($msi.FullName)`"", "/qn", "/l*v", "`"$S\installation.log`"") -PassThru -Wait
$prog = Join-Path $env:LOCALAPPDATA "Programs\Plisur"
$cli = Join-Path $prog "plisur.exe"; $gui = Join-Path $prog "plisur-interface.exe"
Note "$($msi.Name) : installation code $($p.ExitCode) ; plisur.exe $(Test-Path $cli) ; plisur-interface.exe $(Test-Path $gui) ; plisur-mcp.exe $(Test-Path (Join-Path $prog 'plisur-mcp.exe'))"
$null = Lancer $cli "identite creer --nom cabinet" "identite_creer"
$creation = Get-Content "$S\identite_creer.out" -Encoding UTF8 -Raw
$dossier = if ($creation -match 'dans (.+?)\r?\n') { $Matches[1].Trim() } else { "" }
$kit = if ($creation -match 'KIT DE R.CUP.RATION : (.+?)\r?\n') { $Matches[1].Trim() } else { "" }
# Le kit du poste est protégé par DPAPI : illisible hors de cette session. Le guide (§ 2) en fait une copie lisible, à
# imprimer ou à ranger à part ; c'est elle qui se vérifie et qui sert « sans Plisur ».
$protege = $kit -and (Get-Content $kit -TotalCount 1) -eq 'plisur-dpapi v1' -and -not (Select-String -Path $kit -Pattern 'AGE-SECRET-KEY' -Quiet)
Note "VERIF kit_protege_sur_le_poste $(if ($protege) { 'OK' } else { 'ECHEC' })"
New-Item -ItemType Directory -Force C:\cle_usb | Out-Null
$null = Lancer $cli "kit enregistrer C:\cle_usb" "kit_enregistrer"
$kit = "C:\cle_usb\kit_de_recuperation.txt"
Note "dossier du client : $dossier ; copie du kit : $(Test-Path $kit)"
$null = Lancer $cli "identite carte" "carte"
$null = Lancer $cli "identite cle-ssh" "cle_ssh"
# Le guide de l'administrateur (§ 6), mot pour mot, comme dans une nouvelle fenêtre PowerShell : l'installation a mis
# plisur dans le PATH de l'utilisateur.
$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")
$trouve = (Get-Command plisur -ErrorAction SilentlyContinue).Source
Note "VERIF plisur_dans_le_path $(if ($trouve -eq $cli) { 'OK' } else { 'ECHEC' }) ; $trouve"
if ($trouve) {
  Push-Location $E
  plisur identite carte | Where-Object { $_ -match '^(age|recuperation): ' } |
    ForEach-Object { ($_ -split ' ', 2)[1] } | Set-Content -Encoding ascii cabinet_age.pub
  plisur identite cle-ssh | Set-Content -Encoding ascii cabinet_ssh.pub
  Pop-Location
} else {
  (Get-Content "$S\carte.out" -Encoding UTF8 | Where-Object { $_ -match '^(age|recuperation): ' } | ForEach-Object { ($_ -split ' ', 2)[1] }) | Set-Content -Encoding ascii "$E\cabinet_age.pub"
  Copy-Item "$S\cle_ssh.out" "$E\cabinet_ssh.pub"
}
$octets = [IO.File]::ReadAllBytes("$E\cabinet_ssh.pub")
$ascii = $octets.Count -gt 0 -and -not ($octets | Where-Object { $_ -gt 127 })
$meme = ((Get-Content "$E\cabinet_ssh.pub") -join ' ') -eq ((Get-Content "$S\cle_ssh.out" -Encoding UTF8) -join ' ')
$lignes = @(Get-Content "$E\cabinet_age.pub").Count
Note "VERIF cles_du_guide_ascii $(if ($ascii -and $meme -and $lignes -eq 2) { 'OK' } else { 'ECHEC' }) ; cle-ssh $($octets.Count) octets, la même que plisur : $meme ; $lignes ligne(s) age/recuperation"
# Le guide du destinataire (§ 3) : les deux mêmes fichiers, écrits par le client.
New-Item -ItemType Directory -Force C:\cles_exportees | Out-Null
$null = Lancer $cli "identite exporter C:\cles_exportees" "identite_exporter"
$memes = $true
foreach ($n in @("age", "ssh")) {
  $exporte = Get-ChildItem "C:\cles_exportees\*_$n.pub" | Select-Object -First 1
  if (-not $exporte -or ((Get-Content $exporte.FullName) -join "|") -ne ((Get-Content "$E\cabinet_$n.pub") -join "|")) { $memes = $false }
}
Note "VERIF cles_exportees_identiques $(if ($memes) { 'OK' } else { 'ECHEC' })"
Note "clés du destinataire remises : $((Get-Content "$E\cabinet_age.pub").Count) ligne(s) age/recuperation"
if ($kit) { $null = Lancer $cli "kit verifier `"$kit`"" "kit_verifier" }

# --- Le partenaire : WinSCP, sa clé Ed25519 (guide partenaire § 1 et 3)
$zip = Get-ChildItem C:\entree\WinSCP-*.zip | Select-Object -First 1
Expand-Archive $zip.FullName -DestinationPath C:\winscp -Force
Note "$($zip.Name) : $((Get-ChildItem C:\winscp -Name) -join ', ') ; PuTTYgen livré : $(Test-Path C:\winscp\PuTTY\puttygen.exe)"
New-Item -ItemType Directory -Force C:\cles | Out-Null
$keygen = "C:\Windows\System32\OpenSSH\ssh-keygen.exe"
Note "ssh-keygen de Windows présent : $(Test-Path $keygen)"
# Windows Sandbox n'a pas le client OpenSSH, ni la version portable de WinSCP PuTTYgen : le guide (§ 3) propose alors
# l'OpenSSH de GitHub, dont ssh-keygen crée la clé.
$gh = Get-ChildItem C:\entree\OpenSSH-Win64*.zip -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not (Test-Path $keygen) -and $gh) {
  Expand-Archive $gh.FullName -DestinationPath C:\openssh -Force
  $keygen = Get-ChildItem C:\openssh -Recurse -Filter ssh-keygen.exe | Select-Object -First 1 -ExpandProperty FullName
  Note "ssh-keygen de l'OpenSSH de GitHub ($($gh.Name)) : $keygen"
}
# Le guide, sous Windows : le dossier d'abord, puis ssh-keygen (ici sans phrase de passe, pour un script).
New-Item -ItemType Directory -Force "$HOME\.ssh" | Out-Null
$null = Lancer $keygen "-q -t ed25519 -f `"$HOME\.ssh\plisur`" -N `"`" -C atelier" "ssh_keygen"
$null = Lancer "C:\winscp\WinSCP.com" "/keygen `"$HOME\.ssh\plisur`" /output=C:\cles\atelier.ppk" "winscp_keygen"
Note "clé .ppk : $(Test-Path C:\cles\atelier.ppk)"
Copy-Item "$HOME\.ssh\plisur.pub" "$E\atelier.pub"
# Un second partenaire, à certificats seulement (guide admin § 6) : sa clé OpenSSH, convertie une fois sans certificat.
$null = Lancer $keygen "-q -t ed25519 -f `"$HOME\.ssh\atelier2`" -N `"`" -C atelier2" "ssh_keygen_atelier2"
$null = Lancer "C:\winscp\WinSCP.com" "/keygen `"$HOME\.ssh\atelier2`" /output=C:\cles\atelier2_seul.ppk" "winscp_keygen_atelier2_seul"
Copy-Item "$HOME\.ssh\atelier2.pub" "$E\atelier2.pub"
# Un expéditeur qui a le client Plisur (mode B), pour ouvrir aussi un envoi du mode B sans Plisur.
$exp = "C:\atelier3"
$null = Lancer $cli "--dossier $exp identite creer --nom atelier3" "identite_atelier3"
$null = Lancer $cli "--dossier $exp identite cle-ssh" "cle_ssh_atelier3"
Copy-Item "$S\cle_ssh_atelier3.out" "$E\atelier3.pub"
$null = Lancer $cli "--dossier $exp identite carte" "carte_atelier3"
# « Sans Plisur », sous Windows : la clé SSH du client est protégée par DPAPI et ne sert qu'à Plisur (essai du 24/12 :
# WinSCP ne la lit pas). Pour prendre /recus avec un autre client SFTP, le destinataire crée une clé à lui et
# l'administrateur l'ajoute au compte (guide du destinataire, § 9).
$null = Lancer $keygen "-q -t ed25519 -f `"$HOME\.ssh\cabinet_sftp`" -N `"`" -C cabinet_sftp" "ssh_keygen_cabinet_sftp"
$null = Lancer "C:\winscp\WinSCP.com" "/keygen `"$HOME\.ssh\cabinet_sftp`" /output=C:\cles\cabinet.ppk" "winscp_keygen_cabinet"
Copy-Item "$HOME\.ssh\cabinet_sftp.pub" "$E\cabinet_sftp.pub"
"pret" | Out-File -Encoding ascii "$E\sandbox_pret.txt"

# --- L'administrateur a créé les comptes (hôte) : adresse, port, empreinte par un autre chemin (C:\echange)
if (-not (Attendre "$E\comptes_prets.txt" 900)) { Note "comptes jamais prêts : arrêt"; "fini" | Out-File "$E\fini_sandbox.txt"; shutdown.exe /s /t 5; exit }
$cfg = @{}; Get-Content "$E\serveur.txt" | ForEach-Object { $k, $v = $_ -split '=', 2; $cfg[$k] = $v }
$port = $cfg["port"]; $emp = $cfg["empreinte"]; $nue = $emp -replace '^SHA256:', ''
$t = Test-NetConnection $adresse -Port $port -WarningAction SilentlyContinue
Note "connexion TCP à ${adresse}:$port : $($t.TcpTestSucceeded)"

# Le script du guide partenaire § 6, mot pour mot (cmd, ^ et ""), avec une empreinte fausse puis la vraie.
function Depot([string]$empreinte, [string]$nom) {
  $bat = @"
@echo off
C:\winscp\WinSCP.com /log=C:\sortie\$nom.log /command ^
  "open sftp://atelier@${adresse}:$port/ -privatekey=""C:\cles\atelier.ppk"" -hostkey=""ssh-ed25519 255 $empreinte""" ^
  "put ""C:\entree\facture-fournisseur-2026-12.pdf"" /envoyer/cabinet/" ^
  "exit"
exit /b %ERRORLEVEL%
"@
  Set-Content -Encoding ascii "C:\cles\$nom.bat" $bat
  Lancer "cmd.exe" "/c C:\cles\$nom.bat" $nom 180
}
$fausse = ($nue.Substring(0, 10) + $(if ($nue[10] -eq 'A') { 'B' } else { 'A' }) + $nue.Substring(11))
$c = Depot $fausse "depot_empreinte_fausse"
Note "VERIF empreinte_fausse_refusee $(if ($c -ne 0 -and $c -ne 999) { 'OK' } else { 'ECHEC' }) code $c"
$c = Depot $nue "depot"
Note "VERIF depot_winscp $(if ($c -eq 0) { 'OK' } else { 'ECHEC' }) code $c"
# Guide partenaire § 6 : « option batch abort » en première commande. Sans -hostkey, WinSCP demanderait s'il faut
# croire le serveur : le script doit s'arrêter aussitôt au lieu d'attendre (configuration vide : /ini=nul). Puis le
# même script avec l'empreinte : le dépôt passe.
function DepotBatch([string]$hostkey, [string]$fichier, [string]$nom) {
  $bat = @"
@echo off
C:\winscp\WinSCP.com /ini=nul /log=C:\sortie\$nom.log /command ^
  "option batch abort" ^
  "open sftp://atelier@${adresse}:$port/ -privatekey=""C:\cles\atelier.ppk""$hostkey" ^
  "put ""$fichier"" /envoyer/cabinet/" ^
  "exit"
exit /b %ERRORLEVEL%
"@
  Set-Content -Encoding ascii "C:\cles\$nom.bat" $bat
  Lancer "cmd.exe" "/c C:\cles\$nom.bat" $nom 60
}
$bis = "C:\cles\facture-fournisseur-2026-12-bis.pdf"
Copy-Item C:\entree\facture-fournisseur-2026-12.pdf $bis
$debut = Get-Date
$c = DepotBatch "" $bis "batch_abort_sans_empreinte"
Note "VERIF batch_abort_sans_attendre $(if ($c -ne 0 -and $c -ne 999) { 'OK' } else { 'ECHEC' }) ; code $c en $([int]((Get-Date) - $debut).TotalSeconds) s"
# Entre apostrophes : dans une chaîne entre guillemets, PowerShell réduirait "" à " et couperait l'empreinte.
$c = DepotBatch (' -hostkey=""ssh-ed25519 255 ' + $nue + '""') $bis "batch_abort_depot"
Note "VERIF depot_batch_abort $(if ($c -eq 0) { 'OK' } else { 'ECHEC' }) code $c"

# Guide partenaire § 3 : le certificat d'une heure remis par l'administrateur. WinSCP le prend ajouté au .ppk
# (/keygen <clé.ppk> /certificate=<…-cert.pub> ; la conversion seule ne l'ajoute pas, essayé le 24/12) ou détaché
# (réglage DetachedCertificate). Un certificat expiré, ajouté au .ppk de même, est refusé.
function DepotCert([string]$ppk, [string]$extra, [string]$fichier, [string]$nom) {
  $bat = @"
@echo off
C:\winscp\WinSCP.com /ini=nul /log=C:\sortie\$nom.log /command ^
  "option batch abort" ^
  "open sftp://atelier2@${adresse}:$port/ -privatekey=""$ppk"" -hostkey=""ssh-ed25519 255 $nue""$extra" ^
  "put ""$fichier"" /envoyer/cabinet/" ^
  "exit"
exit /b %ERRORLEVEL%
"@
  Set-Content -Encoding ascii "C:\cles\$nom.bat" $bat
  Lancer "cmd.exe" "/c C:\cles\$nom.bat" $nom 60
}
if (Test-Path "$E\atelier2-cert.pub") {
  Copy-Item "$E\atelier2-cert.pub" "$HOME\.ssh\atelier2-cert.pub"
  $null = Lancer "C:\winscp\WinSCP.com" "/keygen `"$HOME\.ssh\atelier2`" /output=C:\cles\atelier2.ppk" "winscp_keygen_atelier2"
  $null = Lancer "C:\winscp\WinSCP.com" "/keygen C:\cles\atelier2.ppk /certificate=`"$HOME\.ssh\atelier2-cert.pub`"" "winscp_keygen_certificat"
  $type = Get-Content C:\cles\atelier2.ppk -TotalCount 1 -ErrorAction SilentlyContinue
  Note "atelier2.ppk : $type"
  $ter = "C:\cles\facture-fournisseur-2026-12-ter.pdf"; Copy-Item C:\entree\facture-fournisseur-2026-12.pdf $ter
  $c = DepotCert "C:\cles\atelier2.ppk" "" $ter "certificat_dans_le_ppk"
  Note "VERIF certificat_winscp $(if ($c -eq 0 -and $type -match 'cert-v01') { 'OK' } else { 'ECHEC' }) ; code $c ; $type"
  $quater = "C:\cles\facture-fournisseur-2026-12-quater.pdf"; Copy-Item C:\entree\facture-fournisseur-2026-12.pdf $quater
  $c = DepotCert "C:\cles\atelier2_seul.ppk" (' -rawsettings DetachedCertificate=""' + "$HOME\.ssh\atelier2-cert.pub" + '""') $quater "certificat_detache"
  Note "VERIF certificat_detache_winscp $(if ($c -eq 0) { 'OK' } else { 'ECHEC' }) ; code $c"
  $c = DepotCert "C:\cles\atelier2_seul.ppk" "" $quater "cle_sans_certificat"
  Note "VERIF cle_seule_refusee $(if ($c -ne 0 -and $c -ne 999) { 'OK' } else { 'ECHEC' }) ; code $c (compte à certificats seulement)"
  Copy-Item C:\cles\atelier2_seul.ppk C:\cles\atelier2_expire.ppk
  $null = Lancer "C:\winscp\WinSCP.com" "/keygen C:\cles\atelier2_expire.ppk /certificate=`"$E\atelier2_expire-cert.pub`"" "winscp_keygen_expire"
  $type = Get-Content C:\cles\atelier2_expire.ppk -TotalCount 1 -ErrorAction SilentlyContinue
  $c = DepotCert "C:\cles\atelier2_expire.ppk" "" $quater "certificat_expire"
  Note "VERIF certificat_expire_refuse $(if ($c -ne 0 -and $c -ne 999 -and $type -match 'cert-v01') { 'OK' } else { 'ECHEC' }) ; code $c ; $type"
} else { Note "VERIF certificat_winscp ECHEC ; aucun certificat remis par l'administrateur" }

# --- Le destinataire reçoit (le facteur passe chaque minute)
$null = Lancer $cli "serveur choisir $adresse $port cabinet $emp" "serveur_choisir"
$null = Lancer $cli "serveur cle-accuses C:\echange\cle_accuses.pub" "serveur_cle_accuses"
# Mode B : atelier3 envoie la facture à cabinet avec le client Plisur ; chacun a la carte de l'autre.
$null = Lancer $cli "--dossier $exp contact ajouter $S\carte.out" "atelier3_contact_cabinet"
$null = Lancer $cli "contact ajouter $S\carte_atelier3.out" "cabinet_contact_atelier3"
# Le numéro de sécurité, le même des deux côtés (guide du destinataire) : lu de chaque côté, comparé, puis vérifié.
$null = Lancer $cli "--dossier $exp contact numero cabinet" "atelier3_numero"
$null = Lancer $cli "contact numero atelier3" "cabinet_numero"
$n1 = @(Get-Content "$S\atelier3_numero.out" -Encoding UTF8)[1]; $n2 = @(Get-Content "$S\cabinet_numero.out" -Encoding UTF8)[1]
Note "numéros de sécurité : $n1 / $n2 ; identiques : $($n1 -eq $n2)"
if ($n1 -and $n1 -eq $n2) {
  $null = Lancer $cli "--dossier $exp contact verifier cabinet `"$n1`"" "atelier3_contact_verifier"
  $null = Lancer $cli "contact verifier atelier3 `"$n2`"" "cabinet_contact_verifier"
}
$null = Lancer $cli "--dossier $exp serveur choisir $adresse $port atelier3 $emp" "atelier3_serveur_choisir"
$c = Lancer $cli "--dossier $exp envoyer cabinet C:\entree\facture-fournisseur-2026-12.pdf --vers-serveur cabinet" "envoi_mode_b" 180
Note "VERIF envoi_mode_b $(if ($c -eq 0) { 'OK' } else { 'ECHEC' }) code $c"
# Guide du destinataire, « sans Plisur » : les fichiers qui attendent sur le serveur (/recus), pris avec un autre client
# SFTP (WinSCP, la clé que l'administrateur a ajoutée au compte), avant que Plisur ne les reçoive et ne les efface.
New-Item -ItemType Directory -Force C:\sans_plisur\recus | Out-Null
$bat = @"
@echo off
C:\winscp\WinSCP.com /ini=nul /log=C:\sortie\recus_sftp.log /command ^
  "option batch abort" ^
  "open sftp://cabinet@${adresse}:$port/ -privatekey=""C:\cles\cabinet.ppk"" -hostkey=""ssh-ed25519 255 $nue""" ^
  "get /recus/* C:\sans_plisur\recus\*" ^
  "exit"
exit /b %ERRORLEVEL%
"@
Set-Content -Encoding ascii C:\cles\recus_sftp.bat $bat
for ($i = 1; $i -le 6; $i++) {
  Start-Sleep 20
  $null = Lancer "cmd.exe" "/c C:\cles\recus_sftp.bat" "recus_sftp_$i" 60
  # Quatre dépôts du mode A, et au moins un morceau et le manifeste de l'envoi du mode B.
  if (@(Get-ChildItem C:\sans_plisur\recus -Filter *.manifeste.age -ErrorAction SilentlyContinue).Count -ge 6) { break }
}
$attendu = (Get-FileHash C:\entree\facture-fournisseur-2026-12.pdf -Algorithm SHA256).Hash
$recu = "C:\recus\facture-fournisseur-2026-12.pdf"
for ($i = 1; $i -le 6 -and -not (Test-Path $recu); $i++) { Start-Sleep 30; $null = Lancer $cli "recevoir --vers C:\recus" "recevoir_$i" }
$ok = (Test-Path $recu) -and ((Get-FileHash $recu -Algorithm SHA256).Hash -eq $attendu)
Note "VERIF recu_identique $(if ($ok) { 'OK' } else { 'ECHEC' }) ; reçus : $((Get-ChildItem C:\recus -Name -ErrorAction SilentlyContinue) -join ', ')"
# EXG-19 : le fichier reçu porte la marque du Web (flux Zone.Identifier, zone 3 : Internet), lue ici par Windows
# lui-même ; c'est elle qu'Office consulte pour ouvrir en mode protégé, et SmartScreen avant de lancer un programme.
$zone = @(Get-Content -LiteralPath $recu -Stream Zone.Identifier -ErrorAction SilentlyContinue)
$motw = @($zone | Where-Object { $_ -eq 'ZoneId=3' }).Count -eq 1
Note "VERIF mark_of_the_web $(if ($motw) { 'OK' } else { 'ECHEC' }) ; Zone.Identifier : $(($zone | Where-Object { $_ -match '=' }) -join ' ; ')"

# --- Guide du destinataire, « sans Plisur » : les dépôts du mode A passés par le serveur, pris plus haut par SFTP,
# ouverts avec age et la ligne age: du kit par la procédure PowerShell du guide ; chaque dépôt comparé à la ligne
# sha256: de son manifeste et à l'original.
$agezip = Get-ChildItem C:\entree\age-v*-windows-amd64.zip -ErrorAction SilentlyContinue | Select-Object -First 1
$chiffres = @(Get-ChildItem C:\sans_plisur\recus -Filter *.age -File -ErrorAction SilentlyContinue)
Note "sans Plisur : age $(if ($agezip) { $agezip.Name } else { 'absent' }) ; $($chiffres.Count) fichier(s) chiffré(s) pris par SFTP dans /recus"
if ($agezip -and $kit -and $chiffres.Count -gt 0) {
  Expand-Archive $agezip.FullName -DestinationPath C:\age -Force
  $env:Path += ";" + (Split-Path (Get-ChildItem C:\age -Recurse -Filter age.exe | Select-Object -First 1).FullName)
  Copy-Item $kit C:\sans_plisur\kit_de_recuperation.txt
  Push-Location C:\sans_plisur
  (Select-String -Path kit_de_recuperation.txt -Pattern '^age: ').Line.Substring(5) | Set-Content -Encoding ascii identite.txt
  New-Item -ItemType Directory clair | Out-Null
  Get-ChildItem recus -File | ForEach-Object { age -d -i identite.txt -o "clair\$($_.Name)" $_.FullName }
  $original = (Get-FileHash C:\entree\facture-fournisseur-2026-12.pdf -Algorithm SHA256).Hash.ToLower()
  $vus = 0; $bons = 0
  foreach ($m in Get-ChildItem clair -Filter *.manifeste.age -File) {
    $l = @(Get-Content $m.FullName -TotalCount 12)
    if ($l[0] -ne 'plisur-manifeste v1' -or -not ($l -match '^mode: A')) { continue }
    $vus++
    $attendu = (@($l | Where-Object { $_ -like 'sha256: *' })[0]) -replace '^sha256: ', ''
    $depot = Join-Path clair ($m.Name -replace '\.manifeste\.age$', '.age')
    if ((Test-Path $depot) -and (Get-FileHash $depot -Algorithm SHA256).Hash.ToLower() -eq $attendu -and $attendu -eq $original) { $bons++ }
  }
  Note "VERIF ouvert_sans_plisur $(if ($vus -ge 1 -and $bons -eq $vus) { 'OK' } else { 'ECHEC' }) ; $bons dépôt(s) du mode A sur $vus identiques à leur manifeste et à l'original"
  # Mode B : le script PowerShell du guide, tel quel ; seul l'identifiant de l'envoi est lu ici, dans son manifeste.
  # $envoi et non $e : PowerShell ne distingue pas $e de $E, le dossier d'échange (essai du 24/12, 11 h 01).
  $envoi = $null
  foreach ($f in Get-ChildItem clair -File) {
    $p = @(Get-Content $f.FullName -TotalCount 2)
    if ($p[0] -eq 'plisur-envoi v1') { $envoi = $p[1] -replace '^envoi: ', '' }
  }
  $okB = $false; $h = ""
  if ($envoi) {
    $morceaux = @{}; $m = $null
    foreach ($f in Get-ChildItem clair -File) {
      # $flux et non $s : PowerShell ne distingue pas $s de $S, le dossier des résultats (essai du 24/12, 11 h 01).
      $flux = [IO.File]::OpenRead($f.FullName); $t = New-Object byte[] 512; $lu = $flux.Read($t, 0, 512); $flux.Close()
      $l = [Text.Encoding]::ASCII.GetString($t, 0, $lu) -split "`n"
      if ($l[0] -eq 'plisur-envoi v1' -and $l[1] -eq "envoi: $envoi") { $m = $f.FullName }
      if ($l[0] -eq 'plisur-morceau v1' -and $l[1] -eq "envoi: $envoi") {
        $debut = ($l[0..5] | ForEach-Object { $_.Length + 1 } | Measure-Object -Sum).Sum
        $morceaux[[int]($l[2] -replace '^numero: ', '')] = @($f.FullName, $debut)
      }
    }
    $sortie = [IO.File]::Create((Join-Path $PWD 'fichier'))
    foreach ($n in 1..[int]((Select-String -Path $m -Pattern '^morceaux: ').Line -replace '^morceaux: ', '')) {
      $flux = [IO.File]::OpenRead($morceaux[$n][0]); [void]$flux.Seek($morceaux[$n][1], 'Begin'); $flux.CopyTo($sortie); $flux.Close()
    }
    $sortie.Close()
    $h = (Get-FileHash fichier -Algorithm SHA256).Hash.ToLower()
    $annonce = (Select-String -Path $m -Pattern '^sha256: ').Line -replace '^sha256: ', ''
    $okB = ($h -eq $annonce) -and ($h -eq $original)
  }
  Note "VERIF mode_b_ouvert_sans_plisur $(if ($okB) { 'OK' } else { 'ECHEC' }) ; envoi $envoi ; $(@($morceaux.Keys).Count) morceau(x) ; empreinte $h"
  Remove-Item identite.txt
  Pop-Location
} else { Note "VERIF ouvert_sans_plisur ECHEC ; rien à ouvrir (age, kit ou fichiers chiffrés manquants)" }

# --- Le partenaire relève son accusé (guide partenaire § 7)
New-Item -ItemType Directory -Force "$S\accuses_atelier" | Out-Null
$bat = @"
@echo off
C:\winscp\WinSCP.com /log=C:\sortie\accuses.log /command ^
  "open sftp://atelier@${adresse}:$port/ -privatekey=""C:\cles\atelier.ppk"" -hostkey=""ssh-ed25519 255 $nue""" ^
  "get /accuses/* C:\sortie\accuses_atelier\*" ^
  "exit"
exit /b %ERRORLEVEL%
"@
Set-Content -Encoding ascii C:\cles\accuses.bat $bat
$c = Lancer "cmd.exe" "/c C:\cles\accuses.bat" "accuses" 180
$n = (Get-ChildItem "$S\accuses_atelier" -File -ErrorAction SilentlyContinue).Count
Note "VERIF accuse_releve $(if ($c -eq 0 -and $n -ge 1) { 'OK' } else { 'ECHEC' }) ; $n accusé(s)"

# --- Le vrai client, à l'écran : ses quatre onglets, la ligne reçue choisie dans Reçus (captures pour la vitrine)
if ($ok -and (Test-Path $gui)) {
  $env:SLINT_SCALE_FACTOR = "1"
  foreach ($o in 0, 1, 2, 3) {
    powershell -NoProfile -ExecutionPolicy Bypass -File C:\entree\capture_onglet.ps1 -Exe $gui -Dossier $dossier -Onglet $o -Ligne $(if ($o -eq 1) { 0 } else { -1 }) -Png "$S\client_onglet_$o.png" *>&1 | Out-File -Append -Encoding utf8 $J
  }
  Note "images du client : $((Get-ChildItem $S -Filter 'client_onglet_*.png').Count)"
}
Note "fin"
"fini" | Out-File -Encoding ascii "$E\fini_sandbox.txt"
shutdown.exe /s /t 5
