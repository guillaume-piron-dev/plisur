# Lance plisur-interface, choisit un onglet (et une ligne de liste) par l'accessibilité de Windows (UI Automation,
# comme un lecteur d'écran), puis capture la fenêtre. Montre aussi ce qu'UI Automation lit dans la fenêtre.
# Chaque étape est notée, horodatée, dans <Png>.etapes.txt ; la sortie d'erreur de Plisur va dans <Png>.stderr.txt :
# si la capture s'arrête en chemin, la dernière étape notée dit où.
# Usage : capture_onglet.ps1 -Exe <exe> -Dossier <d> -Onglet 1 -Ligne 0 -Png <sortie.png> (onglets comptés depuis 0)
#         -Page 1 (Mon coffre) ou 3 (Clé et récupération) ; 2 (Échanger, là où sont les onglets) par défaut, 0 l'accueil.
param([string]$Exe, [string]$Dossier, [int]$Onglet, [int]$Ligne = -1, [string]$Png, [string]$Cherche = "", [int]$Page = 2)
$Etapes = "$Png.etapes.txt"
function Etape([string]$t) { "$(Get-Date -Format 'HH:mm:ss.fff') $t" | Out-File -Append -Encoding utf8 $Etapes }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class FenU {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[void][FenU]::SetProcessDPIAware()
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.TreeScope]
$deja = @(Get-Process plisur-interface -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
Etape "début : onglet $Onglet, ligne $Ligne ; plisur-interface déjà lancés : $(if ($deja.Count) { $deja -join ', ' } else { 'aucun' })"
try {
  $p = Start-Process -FilePath $Exe -ArgumentList @("--dossier", $Dossier) -PassThru -ErrorAction Stop -RedirectStandardError "$Png.stderr.txt" -RedirectStandardOutput "$Png.stdout.txt"
} catch { Etape "lancement impossible : $($_.Exception.Message)"; throw }
$null = $p.Handle # sans cela, PowerShell perd le code de sortie
function Vivant([string]$ou) { if ($p.HasExited) { throw ("plisur-interface arrêté {0}, code 0x{1:X8}" -f $ou, $p.ExitCode) } }
try {
  Etape "lancé, pid $($p.Id)"
  $fen = $null
  for ($i = 0; $i -lt 80 -and $null -eq $fen; $i++) {
    Start-Sleep -Milliseconds 250
    Vivant "avant d'ouvrir sa fenêtre"
    # La fenêtre principale du processus (il a aussi des fenêtres cachées de winit), par son handle : dans Windows
    # Sandbox, UI Automation donne 0 pour le processus de la fenêtre d'AccessKit, qu'on ne peut donc pas chercher par là.
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -eq "Plisur") { $fen = $A::FromHandle($p.MainWindowHandle) }
  }
  if ($null -eq $fen) { throw "fenêtre « Plisur » introuvable en 20 s (titre vu : « $($p.MainWindowTitle) »)" }
  Etape "fenêtre trouvée après $($i * 250) ms"
  # De l'accueil à la page demandée, par le bouton qu'un lecteur d'écran presse.
  if ($Onglet -lt 0 -and $Page -eq 2) { $Page = 0 }
  $debuts = @{ 1 = @("Mon coffre."); 2 = @("Échanger."); 3 = @("Voir ma clé", "M'occuper du kit") }[$Page]
  for ($i = 0; $debuts -and $i -lt 40; $i++) {
    Start-Sleep -Milliseconds 250
    Vivant "à l'accueil"
    $b = $fen.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $n = $_.Current.Name; $debuts | Where-Object { $n.StartsWith($_) } } | Select-Object -First 1
    if ($b) { $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 800; Etape "page $Page ouverte"; break }
  }
  if ($debuts -and -not $b) { throw "page $Page introuvable depuis l'accueil" }
  # AccessKit construit l'arbre d'accessibilité à la première demande : on redemande jusqu'à voir les onglets.
  $tabItems = @()
  # -Onglet -1 : pas d'onglet à choisir (premier lancement, avant l'identité) ; on attend seulement l'affichage.
  if ($Onglet -lt 0) { Start-Sleep -Milliseconds 1500 }
  for ($i = 0; $Onglet -ge 0 -and $i -lt 40 -and $tabItems.Count -le $Onglet; $i++) {
    Start-Sleep -Milliseconds 250
    Vivant "en attendant ses onglets"
    $tout = $fen.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $tabItems = @($tout | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.TabItem" })
  }
  if ($Onglet -ge 0) {
    Etape "onglets vus : $($tabItems.Count)"
    if ($tabItems.Count -le $Onglet) { throw "onglet $Onglet introuvable par UI Automation" }
    $sel = $tabItems[$Onglet].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern)
    $sel.Select()
    Start-Sleep -Milliseconds 800
    Vivant "après le choix de l'onglet $Onglet"
    Etape "onglet $Onglet choisi"
  }
  if ($Ligne -ge 0) {
    $tout = $fen.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $lignes = @($tout | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.ListItem" })
    Etape "lignes de liste vues : $($lignes.Count)"
    if ($lignes.Count -le $Ligne) { throw "ligne $Ligne introuvable ($($lignes.Count) lignes)" }
    $li = $lignes[$Ligne]
    $pat = $null
    if ($li.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) { $pat.Invoke(); $comment = "Invoke" }
    elseif ($li.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$pat)) { $pat.Select(); $comment = "Select" }
    else { throw "ligne $Ligne : ni Invoke ni SelectionItem" }
    Start-Sleep -Milliseconds 800
    Vivant "après le choix de la ligne $Ligne"
    Etape "ligne $Ligne choisie ($comment)"
  }
  $tout = $fen.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  "UI Automation : $($tout.Count) éléments"
  Etape "arbre lu : $($tout.Count) éléments"
  if ($Cherche -ne "") {
    $tout | Where-Object { $_.Current.Name -like "*$Cherche*" } | ForEach-Object { "  [$($_.Current.ControlType.ProgrammaticName)] $($_.Current.Name.Substring(0, [Math]::Min(150, $_.Current.Name.Length)))" }
  }
  $h = [IntPtr]$fen.Current.NativeWindowHandle
  $r = New-Object FenU+RECT; [void][FenU]::GetWindowRect($h, [ref]$r)
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [void][FenU]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save($Png, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  "capture $w x $hh -> $Png"
  Etape "capture $w x $hh enregistrée"
} catch {
  Etape "échec : $($_.Exception.Message)"
  throw
} finally {
  if (-not $p.HasExited) { Stop-Process -Id $p.Id; Etape "plisur-interface arrêté par le script" }
  else { Etape ("plisur-interface déjà sorti, code 0x{0:X8}" -f $p.ExitCode) }
}
