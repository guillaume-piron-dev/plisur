# Lancé dans Windows Sandbox par essayer.ps1 -Parcours : un Windows neuf, sans réseau ni outil de développement. De
# l'installeur au premier fichier rangé au coffre, comme quelqu'un qui n'a que le MSI : aucun serveur, aucun terminal.
# À faire avant chaque version (doc 18 § 4) : la 0.9.0 passait tous les essais, et ce parcours-là y était impossible.
$ErrorActionPreference='Continue'; $S='C:\sortie'; $J="$S\journal.txt"
function Note([string]$t){ "$(Get-Date -Format 'HH:mm:ss') $t" | Out-File -Append -Encoding utf8 $J }
Add-Type -AssemblyName System.Windows.Forms,UIAutomationClient,UIAutomationTypes,System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public static class W{[DllImport("user32.dll")]public static extern bool SetForegroundWindow(IntPtr h);}'
$A=[System.Windows.Automation.AutomationElement]; $script:n=0
function Image([string]$n){ $script:n++; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $m=New-Object Drawing.Bitmap $b.Width,$b.Height; $g=[Drawing.Graphics]::FromImage($m); $g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size); $m.Save("$S\$('{0:00}' -f $script:n)_$n.png"); $g.Dispose();$m.Dispose() }
function Fen { $script:p=Get-Process plisur-interface -EA 0 | ? {$_.MainWindowHandle -ne 0} | select -First 1; if($p){ $A::FromHandle($p.MainWindowHandle) } }
function Trouve([string]$debut,[int]$s=15){ for($i=0;$i -lt $s*2;$i++){ $w=Fen; if($w){ foreach($e in $w.FindAll('Descendants',[System.Windows.Automation.Condition]::TrueCondition)){ if($e.Current.Name -like "$debut*"){ return $e } } }; Start-Sleep -Milliseconds 500 }; $null }
function Presse([string]$debut){ $e=Trouve $debut; if(-not $e){ Note "ABSENT $debut"; Image "absent"; return }; try{ $e.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Note "PRESSE $($e.Current.Name)" }catch{ Note "ECHEC $debut : $_" }; Start-Sleep 2 }
function Ecrit([string]$debut,[string]$v){ $e=Trouve $debut; if(-not $e){ Note "ABSENT $debut"; return }; $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($v); Note "ECRIT $debut = $v"; Start-Sleep 1 }
$script:ok=0; $script:ko=0
function Verif([string]$quoi,[bool]$bon){ if($bon){ $script:ok++ }else{ $script:ko++; Image "echec" }; Note "VERIF $(if($bon){'OK   '}else{'ECHEC'}) $quoi" }
function Vu([string]$debut,[int]$s=15){ $e=Trouve $debut $s; Verif $(if($e){ $e.Current.Name }else{ $debut }) ([bool]$e) }
Note "debut ; cargo : $([bool](Get-Command cargo -EA 0)) ; git : $([bool](Get-Command git -EA 0)) ; python installe : $(Test-Path $env:LOCALAPPDATA\Programs\Python)"
$msi=(Get-ChildItem C:\entree\*.msi | select -First 1).FullName
$t=Get-Date; $q=Start-Process msiexec -ArgumentList '/i',"`"$msi`"",'/passive' -Wait -PassThru; Verif "installation, code $($q.ExitCode), $([int]((Get-Date)-$t).TotalSeconds) s" ($q.ExitCode -eq 0)
$lnk=Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs","$env:USERPROFILE\Desktop","$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter *lisur*.lnk -EA 0
Verif "icônes : $(($lnk | % FullName) -join ' ; ')" (@($lnk).Count -eq 2)
Start-Sleep 6; Verif "Plisur s'ouvre seul après l'installation" ([bool](Get-Process plisur-interface -EA 0)); if(-not (Get-Process plisur-interface -EA 0)){ Start-Process ($lnk | select -First 1).FullName; Start-Sleep 6 }
Vu 'Mise en route, étape 1'; Image 'bienvenue'
[void][W]::SetForegroundWindow($p.MainWindowHandle); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('Camille Martin'); Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 3
Vu 'Identité créée'; Vu 'Mise en route, étape 2'; Image 'kit'
New-Item -ItemType Directory C:\cle_usb | Out-Null
Ecrit 'Dossier où enregistrer' 'C:\cle_usb'; Presse 'Enregistrer une copie lisible'; Vu 'Copie du kit'; Image 'kit_enregistre'
Presse 'Vérifier que ce kit'; Vu 'Kit valide'; Presse 'Effacer le kit'; Vu 'Kit effacé'; Image 'kit_range'
Presse 'Mise en route terminée'; Vu 'Que voulez-vous faire'; Image 'accueil'
Presse 'Mon coffre. Garder'; Vu 'Glissez des fichiers ou des dossiers ici'; Image 'coffre_vide'
$docs=[Environment]::GetFolderPath('MyDocuments')
Set-Content "$docs\contrat été.txt" 'le contrat' -Encoding utf8; [IO.File]::WriteAllBytes("$docs\photos.zip",(New-Object byte[] 30000000))
# La vraie fenêtre de choix de Windows, au clavier.
$e=Trouve 'Choisir des fichiers'; [void][W]::SetForegroundWindow($p.MainWindowHandle); $e.SetFocus(); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait(' '); Start-Sleep 5; Image 'choisir'
[System.Windows.Forms.Clipboard]::SetText("`"$docs\contrat été.txt`" `"$docs\photos.zip`""); [System.Windows.Forms.SendKeys]::SendWait('^v'); Start-Sleep 1; [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 5
Vu '2 fichiers sont au coffre' 30; Vu 'contrat été.txt, rangé'; Vu 'photos.zip, rangé'; Image 'coffre_range'
$l=Trouve 'contrat été.txt, rangé'; if($l){ try{ $l.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }catch{ try{ $l.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select() }catch{ $l.SetFocus() } }; Start-Sleep 1 }
Presse 'Ouvrir une copie en clair'; Start-Sleep 5; Image 'fichier_ouvert'
Note "programmes devant : $((Get-Process | ? {$_.MainWindowTitle} | % {"$($_.ProcessName)=$($_.MainWindowTitle)"}) -join ' ; ')"
Get-Process notepad -EA 0 | Stop-Process -Force; Start-Sleep 2
Vu '1 copie ouverte'; Presse 'Effacer les copies ouvertes'; Vu '1 copie(s) en clair'; Image 'copies_effacees'
Note "coffre : $((Get-ChildItem "$docs\Plisur - coffre" -Recurse -File | % {"$($_.Name.Substring([Math]::Max(0,$_.Name.Length-16))) $($_.Length)"}) -join ' ; ')"
Verif "les originaux n'ont pas bougé" ((Test-Path "$docs\contrat été.txt") -and (Test-Path "$docs\photos.zip"))
Verif "aucun nom lisible dans le coffre" (-not (Get-ChildItem "$docs\Plisur - coffre" -Recurse | ? Name -match 'contrat|photos'))
Stop-Process -Id $p.Id; Start-Sleep 2; Start-Process ($lnk | select -First 1).FullName; Start-Sleep 5
Vu 'Mon coffre. Garder des fichiers chiffrés sur cet ordinateur. Sans serveur, sans réseau, tout de suite. 2 fichiers'; Image 'relance'
Note "RESULTAT $($script:ok) OK, $($script:ko) ECHEC"; 'fini' | Out-File "$S\fini.txt"
