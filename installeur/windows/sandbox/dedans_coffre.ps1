# Dans la Sandbox : Mon coffre à la vraie souris et au vrai clavier, avec le vrai Explorateur et son presse-papiers.
# Lancé par essayer.ps1 -Coffre. Chaque étape est vérifiée ; journal, images et fini.txt dans C:\sortie.
$ErrorActionPreference = "Continue"
$s = "C:\sortie"; $j = "$s\journal.txt"; $script:ok = 0; $script:ko = 0
function Dire([string]$t) { "$(Get-Date -Format HH:mm:ss) $t" | Out-File -Append -Encoding utf8 $j }
function Verifier([string]$quoi, [bool]$vrai, [string]$vu = "") { if ($vrai) { $script:ok++; Dire "OK     $quoi" } else { $script:ko++; Dire "ECHEC  $quoi ; vu : $vu" } }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class S {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
[void][S]::SetProcessDPIAware()
function Souris([uint32]$f) { [S]::mouse_event($f, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }
function Aller([int]$x, [int]$y) { [void][S]::SetCursorPos($x, $y); Souris 1 }
function Clic([int]$x, [int]$y) { Aller $x $y; Souris 2; Souris 4; Start-Sleep -Milliseconds 700 }
function ClicDroit([int]$x, [int]$y) { Aller $x $y; Souris 8; Souris 16; Start-Sleep -Milliseconds 900 }
function Double([int]$x, [int]$y) { Aller $x $y; foreach ($f in 2, 4, 2, 4) { [S]::mouse_event($f, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 900 }
function Touche([byte[]]$k) { foreach ($c in $k) { [S]::keybd_event($c, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }; [array]::Reverse($k); foreach ($c in $k) { [S]::keybd_event($c, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 900 }
function Appuyer([byte]$k) { [S]::keybd_event($k, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
function Lacher([byte]$k) { [S]::keybd_event($k, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
function Glisser([int]$x, [int]$y, [int]$a, [int]$b, [string]$image) {
  Aller $x $y; Souris 2
  for ($i = 1; $i -le 20; $i++) { Aller ($x + ($a - $x) * $i / 20) ($y + ($b - $y) * $i / 20) }
  Start-Sleep -Milliseconds 400; if ($image) { Photo $image }; Souris 4; Start-Sleep -Milliseconds 1500
}
function Photo([string]$n) {
  $e = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object System.Drawing.Bitmap $e.Width, $e.Height
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose(); $b.Save("$s\$n.png"); $b.Dispose()
}
$Uia = [System.Windows.Automation.AutomationElement]; $Portee = [System.Windows.Automation.TreeScope]; $Vrai = [System.Windows.Automation.Condition]::TrueCondition
function Tout { @($script:fen.FindAll($Portee::Descendants, $Vrai)) }
function Nommes([string]$debut) { @(Tout | Where-Object { $_.Current.Name.StartsWith($debut) }) }
function Lignes { @(Tout | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.ListItem" }) }
function Noms { (Lignes | ForEach-Object { ($_.Current.Name -split ",")[0] }) -join " | " }
function Milieu($e) { $r = $e.Current.BoundingRectangle; @([int]($r.X + 120), [int]($r.Y + $r.Height / 2)) }
function Ou([string]$debut) { $e = Nommes $debut | Select-Object -First 1; if (-not $e) { Dire "introuvable : $debut"; return @(5, 5) }; Milieu $e }
function Bouton([string]$debut) { $e = Nommes $debut | Select-Object -First 1; if ($e) { $r = $e.Current.BoundingRectangle; Clic ($r.X + $r.Width / 2) ($r.Y + $r.Height / 2) } else { Dire "bouton introuvable : $debut" } }
function Attendre([scriptblock]$c, [int]$s2 = 20) { for ($i = 0; $i -lt $s2 * 4; $i++) { if (& $c) { return $true }; Start-Sleep -Milliseconds 250 }; $false }
try {
  $d = "C:\essai"; New-Item -ItemType Directory -Force "$d\Factures\2026" | Out-Null
  foreach ($n in "a", "b", "c", "d") { Set-Content "$d\$n.txt" "contenu de $n" -Encoding utf8 }
  Set-Content "$d\Factures\edf.txt" "edf"; Set-Content "$d\Factures\2026\eau.txt" "eau"
  & C:\entree\plisur.exe --dossier C:\poste identite creer --nom William | Out-Null
  $p = Start-Process C:\entree\plisur-interface.exe -ArgumentList "--dossier", "C:\poste" -PassThru -RedirectStandardError "$s\stderr.txt"
  [void](Attendre { $p.Refresh(); $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -eq "Plisur" })
  $script:fen = $Uia::FromHandle($p.MainWindowHandle)
  [void][S]::MoveWindow($p.MainWindowHandle, 0, 0, 1880, 1640, $true); [void][S]::SetForegroundWindow($p.MainWindowHandle); Start-Sleep 2
  [void](Attendre { (Nommes "Mon coffre.").Count -gt 0 }); Bouton "Mon coffre."; Start-Sleep 1
  Verifier "le coffre vide invite à glisser" ((Nommes "Glissez des fichiers ou des dossiers ici").Count -gt 0)
  # 1. Copié dans l'Explorateur (même presse-papiers), collé dans le coffre.
  Set-Clipboard -Path "$d\a.txt", "$d\b.txt", "$d\c.txt", "$d\Factures"
  $c = Ou "Glissez des fichiers ou des dossiers ici"; Clic $c[0] ($c[1] + 220); Touche 0x11, 0x56
  [void](Attendre { (Lignes).Count -eq 4 }); Bouton "Trier par Nom"
  Verifier "Ctrl+V : trois fichiers et un dossier" ((Noms) -eq "Dossier Factures | a.txt | b.txt | c.txt") (Noms)
  Photo "1_colles"
  # 2. Clic, Maj+clic, Ctrl+clic.
  $a = Ou "a.txt,"; $b = Ou "b.txt,"; $c = Ou "c.txt,"; $f = Ou "Dossier Factures"
  Clic $a[0] $a[1]; Appuyer 0x10; Clic $c[0] $c[1]; Lacher 0x10
  Verifier "Maj+clic : trois choisis" ((Nommes "Copier 3 éléments").Count -eq 1)
  Appuyer 0x11; Clic $b[0] $b[1]; Lacher 0x11
  Verifier "Ctrl+clic : deux restent" ((Nommes "Copier 2 éléments").Count -eq 1)
  Photo "2_selection"
  # 3. Le clic droit garde le lot et montre le menu.
  ClicDroit $c[0] $c[1]; Photo "3_menu"
  Verifier "le clic droit garde les deux" ((Nommes "Copier 2 éléments").Count -eq 1)
  Touche 0x1B
  ClicDroit $b[0] $b[1]; Photo "3_menu_un_seul"; Touche 0x1B
  Verifier "clic droit ailleurs : celui-là seul" ((Nommes "Copier b.txt").Count -eq 1)
  # 4. Glisser deux fichiers sur le dossier.
  Clic $a[0] $a[1]; Appuyer 0x11; Clic $c[0] $c[1]; Lacher 0x11
  Glisser $a[0] $a[1] $f[0] $f[1] "4_glisser"
  Verifier "glissés dans le dossier" ((Noms) -eq "Dossier Factures | b.txt") (Noms)
  # 5. Double-clic : on entre ; couper, remonter, coller.
  $f = Ou "Dossier Factures"; Double $f[0] $f[1]
  Verifier "double-clic : le dossier s'ouvre" ((Noms) -eq "Dossier 2026 | a.txt | c.txt | edf.txt") (Noms)
  Photo "5_dossier"
  $a = Ou "a.txt,"; Clic $a[0] $a[1]; Touche 0x11, 0x58; Touche 0x08
  Touche 0x11, 0x56
  Verifier "couper, remonter, coller" ((Noms) -eq "Dossier Factures | a.txt | b.txt") (Noms)
  # 6. Copier vers l'Explorateur : ce que Windows trouve dans le presse-papiers.
  $f = Ou "Dossier Factures"; Clic $f[0] $f[1]; Touche 0x11, 0x43
  [void](Attendre { (Get-Clipboard -Format FileDropList).Count -eq 1 })
  New-Item -ItemType Directory -Force C:\recu | Out-Null
  $x = Start-Process explorer.exe C:\recu -PassThru; Start-Sleep 5
  $sh = (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.LocationURL -like "*recu*" } | Select-Object -First 1
  [void][S]::MoveWindow([IntPtr]$sh.HWND, 1890, 0, 1140, 1640, $true); [void][S]::SetForegroundWindow([IntPtr]$sh.HWND); Start-Sleep 2
  $e = $Uia::FromHandle([IntPtr]$sh.HWND).Current.BoundingRectangle; Clic ($e.X + $e.Width - 160) ($e.Y + $e.Height - 300); Touche 0x11, 0x56; Start-Sleep 3
  Photo "6_explorateur"
  $r = @(Get-ChildItem C:\recu -Recurse -File | ForEach-Object { $_.FullName.Substring(8) }) -join " | "
  Verifier "collé par l'Explorateur, sous-dossiers compris" ($r -eq "Factures\c.txt | Factures\edf.txt | Factures\2026\eau.txt" -and (Get-Content C:\recu\Factures\2026\eau.txt) -eq "eau") $r
  # 7. Glisser depuis l'Explorateur.
  $sh.Navigate("C:\essai"); Start-Sleep 3
  $fx = $Uia::FromHandle([IntPtr]$sh.HWND)
  $it = @($fx.FindAll($Portee::Descendants, $Vrai) | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.ListItem" -and $_.Current.Name -in "d.txt", "d" }) | Select-Object -First 1
  if ($it) { $q = $it.Current.BoundingRectangle; $z = Ou "b.txt,"; Glisser ($q.X + 30) ($q.Y + $q.Height / 2) $z[0] ($z[1] + 240) "7_depuis_explorateur" } else { Dire "d.txt introuvable dans l'Explorateur" }
  [void](Attendre { (Noms) -like "*d.txt*" } 10)
  Verifier "glissé depuis l'Explorateur" ((Noms) -eq "Dossier Factures | a.txt | b.txt | d.txt") (Noms)
  # 7 bis. Copies effacées : le presse-papiers les oublie. Second lancement : la même fenêtre repasse devant.
  Bouton "Effacer les copies ouvertes"; [void](Attendre { (Get-Clipboard -Format FileDropList).Count -eq 0 })
  Verifier "copies effacées, oubliées par le presse-papiers" ((Get-Clipboard -Format FileDropList).Count -eq 0)
  [void][S]::SetForegroundWindow([IntPtr]$sh.HWND); $p2 = Start-Process C:\entree\plisur-interface.exe -ArgumentList "--dossier", "C:\poste" -PassThru; Start-Sleep 4
  Verifier "un second lancement n'ouvre pas de seconde fenêtre" ($p2.HasExited -and @(Get-Process plisur-interface).Count -eq 1)
  Verifier "la première repasse devant" ([S]::GetForegroundWindow() -eq $p.MainWindowHandle)
  # 8. Tout choisir, Suppr, confirmer.
  [void][S]::SetForegroundWindow($p.MainWindowHandle); $b = Ou "b.txt,"; Clic $b[0] $b[1]; Touche 0x11, 0x41; Touche 0x2E
  Photo "8_question"
  Verifier "une seule question pour le lot" ((Nommes "Effacer pour de bon 4 éléments, contenu des dossiers compris").Count -eq 1)
  Bouton "Effacer du coffre pour de bon"
  Verifier "tout est retiré" ((Lignes).Count -eq 0) (Noms)
  Verifier "les originaux n'ont pas bougé" ((Get-ChildItem $d -Recurse -File).Count -eq 6)
  Photo "9_fin"
} catch { $script:ko++; Dire "ECHEC  exception : $($_.Exception.Message) ligne $($_.InvocationInfo.ScriptLineNumber)" ; Photo "exception" }
Dire "RESULTAT $($script:ok) OK, $($script:ko) ECHEC"
"fini" | Set-Content "$s\fini.txt"
