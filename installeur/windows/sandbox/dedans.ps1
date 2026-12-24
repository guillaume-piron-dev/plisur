# Lancé dans Windows Sandbox par essayer.ps1, à l'ouverture de la session : un Windows neuf, sans réseau, compte WDAGUtilityAccount.
# Pour chaque MSI de C:\entree (dans l'ordre des versions) : installation comme un utilisateur ordinaire, premier
# lancement de `plisur diagnostic`, désinstallation. Avec le dernier MSI, s'il démarre : identités d'essai et images
# des écrans. Tout ce qu'il produit va dans C:\sortie ; il éteint la Sandbox à la fin.
$ErrorActionPreference = "Continue"
$S = "C:\sortie"
$J = Join-Path $S "journal.txt"
function Note([string]$t) { "$(Get-Date -Format s) $t" | Out-File -Append -Encoding utf8 $J }
Note "debut ; compte $env:USERNAME ; Windows $([Environment]::OSVersion.Version)"
Note "vcruntime140.dll dans System32 : $(Test-Path C:\Windows\System32\vcruntime140.dll)"
$dossier = Join-Path $env:LOCALAPPDATA "Programs\Plisur"
$cli = Join-Path $dossier "plisur.exe"
$gui = Join-Path $dossier "plisur-interface.exe"
# Un programme à qui il manque une DLL ne démarre pas (0xC0000135) ou attend sur une boîte de dialogue : délai, arrêt.
function Essai([string]$exe, [string[]]$arguments, [string]$nom) {
  $o = Join-Path $S "$nom.out"
  $q = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -NoNewWindow -RedirectStandardOutput $o -RedirectStandardError "$o.err"
  $null = $q.Handle # sans cela, PowerShell perd le code de sortie
  if (-not $q.WaitForExit(20000)) { Stop-Process -Id $q.Id -Force; Note "$nom : bloqué 20 s"; return $false }
  $code = $q.ExitCode
  $lu = @(Get-Content $o -TotalCount 2)
  Note ("{0} : code {1} (0x{2:X8}) ; {3}" -f $nom, $code, $code, ($lu -join ' | '))
  # Démarré : il a écrit son diagnostic (code 1 s'il signale un échec, par exemple aucune identité encore créée).
  return ($code -ne -1073741515 -and $lu.Count -gt 0 -and $lu[0] -like "INFO*version*")
}
$msis = @(Get-ChildItem C:\entree\*.msi | Sort-Object { [version]($_.BaseName -replace '^Plisur-([0-9.]+)-.*$', '$1') })
for ($i = 0; $i -lt $msis.Count; $i++) {
  $msi = $msis[$i]
  $p = Start-Process msiexec.exe -ArgumentList @("/i", "`"$($msi.FullName)`"", "/qn", "/l*v", "`"$S\$($msi.BaseName).log`"") -PassThru -Wait
  Note "$($msi.Name) : installation, code $($p.ExitCode) ; plisur.exe $(Test-Path $cli), plisur-interface.exe $(Test-Path $gui)"
  # L'icône Plisur : dans l'exe (ressource Windows), sur le raccourci du menu Démarrer et dans « Programmes et fonctionnalités ».
  $lnk = Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | Where-Object Name -like "Plisur*" | Select-Object -First 1
  if ($lnk) { $w = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk.FullName); Note "raccourci $($lnk.Name) : cible $($w.TargetPath) ; icône $($w.IconLocation)" } else { Note "raccourci Plisur : absent du menu Démarrer" }
  # Un MSI par utilisateur range ses informations pour « Programmes et fonctionnalités » sous Installer\UserData\<SID>.
  $arp = @(Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall -ErrorAction SilentlyContinue) +
    @(Get-ChildItem "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\*\Products\*\InstallProperties" -ErrorAction SilentlyContinue) |
    Get-ItemProperty | Where-Object DisplayName -like "Plisur*" | Select-Object -First 1
  Note "Programmes et fonctionnalités : $(if ($arp) { "$($arp.DisplayName), icône $($arp.DisplayIcon)" } else { 'absent' })"
  if (Test-Path $gui) { Add-Type -AssemblyName System.Drawing; [System.Drawing.Icon]::ExtractAssociatedIcon($gui).ToBitmap().Save((Join-Path $S "icone_exe_$($msi.BaseName).png"), [System.Drawing.Imaging.ImageFormat]::Png); Note "icône de l'exe extraite" }
  $ok = Essai $cli @("--dossier", "C:\essai_$i", "diagnostic") "diagnostic_$($msi.BaseName)"
  if ($ok -and $i -eq $msis.Count - 1) {
    & C:\entree\preparer_ecrans.ps1 -Cli $cli -Racine C:\demo *>&1 | Out-File -Append -Encoding utf8 $J
    Note "identités d'essai préparées"
    $e = Join-Path $S "ecrans"
    New-Item -ItemType Directory -Force $e | Out-Null
    # Premier lancement de la fenêtre, observé de l'extérieur : vivante ? quelles fenêtres ? image du bureau entier.
    $g = Start-Process -FilePath $gui -ArgumentList @("--dossier", "C:\demo\ecran_vide") -PassThru
    $null = $g.Handle
    Start-Sleep 12
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
    $A = [System.Windows.Automation.AutomationElement]
    $noms = @($A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition) |
      ForEach-Object { "$($_.Current.Name) [pid $($_.Current.ProcessId)]" })
    $etat = if ($g.HasExited) { "arrêtée, code 0x{0:X8}" -f $g.ExitCode } else { "vivante, titre « $($g.MainWindowTitle) »" }
    Note "interface (pid $($g.Id)) : $etat ; fenêtres du bureau : $($noms -join ' ; ')"
    $err = "C:\demo\ecran_vide\erreur_au_lancement.txt"
    if (Test-Path $err) { Note "erreur_au_lancement.txt : $(Get-Content $err -Raw)" }
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $gr = [System.Drawing.Graphics]::FromImage($bmp); $gr.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $gr.Dispose()
    $bmp.Save((Join-Path $S "bureau.png"), [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    $g.Refresh()
    $fenetre = (-not $g.HasExited) -and $g.MainWindowTitle -eq "Plisur"
    if (-not $g.HasExited) { Stop-Process -Id $g.Id }
    if (-not $fenetre) { Note "pas de fenêtre « Plisur » : images sautées (voir bureau.png)" }
    if ($fenetre) {
    $env:SLINT_SCALE_FACTOR = "1"
    powershell -NoProfile -ExecutionPolicy Bypass -File C:\entree\capture_onglet.ps1 -Exe $gui -Dossier C:\demo\ecran_vide -Onglet -1 -Png (Join-Path $e "premier_lancement_100_clair.png") *>&1 | Out-File -Append -Encoding utf8 $J
    Remove-Item Env:SLINT_SCALE_FACTOR
    & C:\entree\captures_ecrans.ps1 -Exe $gui -Dossier C:\demo\ecran_alice -Sortie $e *>&1 | Out-File -Append -Encoding utf8 $J
    Note "images : $((Get-ChildItem $e -Filter *.png).Count)"
    }
  }
  $p = Start-Process msiexec.exe -ArgumentList @("/x", "`"$($msi.FullName)`"", "/qn") -PassThru -Wait
  Note "$($msi.Name) : désinstallation, code $($p.ExitCode) ; dossier restant : $(Test-Path $dossier)"
}
Note "fin"
"fini" | Out-File -Encoding ascii (Join-Path $S "fini.txt")
shutdown.exe /s /t 5
