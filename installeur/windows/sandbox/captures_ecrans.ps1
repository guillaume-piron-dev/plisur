# Images des écrans de Plisur à 100, 150 et 200 %, en clair et en sombre, écran par écran (choisis par UI Automation,
# comme un lecteur d'écran) : 9 écrans × 3 échelles × 2 thèmes = 54 images.
# Usage : captures_ecrans.ps1 -Exe <plisur-interface.exe> -Dossier <dossier de démonstration> -Sortie <dossier>
#         [-ParCapture 60] [-Limite 1200]
# Chaque capture a au plus -ParCapture secondes, l'ensemble -Limite secondes : une capture bloquée est arrêtée, notée
# avec sa dernière étape (<image>.etapes.txt), et la suite continue.
param([string]$Exe, [string]$Dossier, [string]$Sortie, [int]$ParCapture = 60, [int]$Limite = 1200)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Sortie | Out-Null
$script = Join-Path $PSScriptRoot "capture_onglet.ps1"
# L'accueil, Mon coffre et la clé, puis les onglets d'Échanger ; la ligne choisie : Carole (à vérifier) dans Contacts, pour montrer la saisie du
# numéro. Les autres listes de la démonstration sont vides (aucun serveur dans la Sandbox).
$noms = @("accueil", "coffre", "cle", "envoyer", "recus", "envoyes", "accuses", "contacts", "serveur")
$pages = @(0, 1, 3, 2, 2, 2, 2, 2, 2)
$onglets = @(-1, -1, -1, 0, 1, 2, 3, 4, 5)
$lignes = @(-1, -1, -1, -1, -1, -1, -1, 1, -1)
$debut = Get-Date
$faites = 0; $bloquees = 0; $sautees = 0
foreach ($theme in @("clair", "sombre")) {
  foreach ($echelle in @("1", "1.5", "2")) {
    $env:SLINT_SCALE_FACTOR = $echelle
    $env:PLISUR_THEME = $theme
    for ($o = 0; $o -lt $noms.Count; $o++) {
      $png = Join-Path $Sortie ("{0}_{1}_{2}.png" -f $noms[$o], ([int]([double]$echelle * 100)), $theme)
      if (((Get-Date) - $debut).TotalSeconds -gt $Limite) { $sautees++; continue }
      $avant = @(Get-Process plisur-interface -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
      $arguments = '-NoProfile -ExecutionPolicy Bypass -File "{0}" -Exe "{1}" -Dossier "{2}" -Onglet {3} -Ligne {4} -Png "{5}" -Page {6}' -f $script, $Exe, $Dossier, $onglets[$o], $lignes[$o], $png, $pages[$o]
      $c = Start-Process powershell -ArgumentList $arguments -PassThru -NoNewWindow -RedirectStandardOutput "$png.capture.txt" -RedirectStandardError "$png.capture.err.txt"
      $null = $c.Handle
      if ($c.WaitForExit($ParCapture * 1000)) {
        if (Test-Path $png) { $faites++; Get-Content "$png.capture.txt" -Tail 1 }
        else { "capture $png : échec ; $(Get-Content "$png.etapes.txt" -Tail 1 -ErrorAction SilentlyContinue)" }
      } else {
        $bloquees++
        Stop-Process -Id $c.Id -Force -ErrorAction SilentlyContinue
        # Seulement les plisur-interface lancés par cette capture.
        Get-Process plisur-interface -ErrorAction SilentlyContinue | Where-Object { $avant -notcontains $_.Id } | Stop-Process -Force -ErrorAction SilentlyContinue
        "capture $png : bloquée $ParCapture s, arrêtée ; dernière étape : $(Get-Content "$png.etapes.txt" -Tail 1 -ErrorAction SilentlyContinue)"
      }
    }
  }
}
Remove-Item Env:SLINT_SCALE_FACTOR, Env:PLISUR_THEME
"captures : $faites faites, $bloquees bloquées, $sautees sautées (limite de $Limite s), en $([int]((Get-Date) - $debut).TotalSeconds) s"
