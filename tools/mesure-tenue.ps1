# Masque la VRAIE barre des tâches pendant une durée donnée et relève si elle le reste, puis la rend.
# Usage : ./tools/mesure-tenue.ps1 [-Secondes 60] [-Captures <dossier>]
#         seulement avec l'accord de l'auteur, panneau Terminal, après `cargo build --release`
# Win+T fait remonter une barre en masquage automatique : sans cela, elle est hors de l'écran et rien n'est prouvé.
# Aucune entrée souris. Retour à tout moment : Ctrl+Alt+Maj+F11.
param([int]$Secondes = 60, [string]$Captures)
$ErrorActionPreference = 'Stop'
$sortie = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release'
$programme = Join-Path $sortie 'abysse.exe'
$garde = Join-Path $sortie 'abysse-garde.exe'

Add-Type -AssemblyName System.Drawing
Add-Type -Namespace Mesure -Name Natif -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Cadre { public int Gauche, Haut, Droite, Bas; }
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string classe, string titre);
[DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
[DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint cle, out byte alpha, out uint options);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Cadre cadre);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(long point);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint options);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr contexte);
[DllImport("user32.dll")] public static extern void keybd_event(byte touche, byte code, uint options, UIntPtr extra);
'@
# Pixels réels, comme la barre (DPI par moniteur v2).
[void][Mesure.Natif]::SetThreadDpiAwarenessContext([IntPtr](-4))
$hauteur = [Mesure.Natif]::GetSystemMetrics(1)

function Get-Barre { [Mesure.Natif]::FindWindowW('Shell_TrayWnd', $null) }

function Get-Cadre {
    $cadre = New-Object Mesure.Natif+Cadre
    [void][Mesure.Natif]::GetWindowRect((Get-Barre), [ref]$cadre)
    $cadre
}

function Test-Sortie { (Get-Cadre).Haut -lt $hauteur - 10 }

# Lecture directe, sans le code d'Abysse.
function Get-Releve {
    $barre = Get-Barre
    if ($barre -eq [IntPtr]::Zero) { return 'barre absente' }
    $styles = [Mesure.Natif]::GetWindowLongPtr($barre, -20).ToInt64()
    $cle = [uint32]0; $alpha = [byte]0; $options = [uint32]0
    $lu = [Mesure.Natif]::GetLayeredWindowAttributes($barre, [ref]$cle, [ref]$alpha, [ref]$options)
    $masquee = ($styles -band 0x80020) -eq 0x80020 -and $lu -and $alpha -eq 0
    $position = 'hors écran'; $souris = 'sans objet'
    if (Test-Sortie) {
        $cadre = Get-Cadre
        $point = ([long][int](($cadre.Haut + $cadre.Bas) / 2) -shl 32) -bor [long][int](($cadre.Gauche + $cadre.Droite) / 2)
        $dessous = [Mesure.Natif]::GetAncestor([Mesure.Natif]::WindowFromPoint($point), 2)
        $position = 'remontée'
        $souris = if ($dessous -eq $barre) { 'pour la barre' } else { 'pour la fenêtre dessous' }
    }
    "masquée=$(if ($masquee) { 'oui' } else { 'NON' }) position=$position clics=$souris"
}

function Send-Touches([byte[]]$touches) {
    foreach ($t in $touches) { [Mesure.Natif]::keybd_event($t, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($touches)
    foreach ($t in $touches) { [Mesure.Natif]::keybd_event($t, 0, 2, [UIntPtr]::Zero) }
}

function Save-Bas([string]$nom) {
    if (-not $Captures) { return }
    $cadre = Get-Cadre
    $image = New-Object Drawing.Bitmap ($cadre.Droite - $cadre.Gauche), ($cadre.Bas - $cadre.Haut)
    $dessin = [Drawing.Graphics]::FromImage($image)
    try {
        $dessin.CopyFromScreen($cadre.Gauche, $cadre.Haut, 0, 0, $image.Size)
        $image.Save((Join-Path $Captures "$nom.png"))
    } finally { $dessin.Dispose(); $image.Dispose() }
}

# Fait remonter la barre, relève, puis rend le premier plan à la fenêtre qui l'avait.
function Test-Remontee([string]$nom) {
    $devant = [Mesure.Natif]::GetForegroundWindow()
    Send-Touches 0x5B, 0x54   # Win+T
    $limite = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Sortie) -and $limite.ElapsedMilliseconds -lt 2000) { Start-Sleep -Milliseconds 50 }
    Start-Sleep -Milliseconds 600   # fin de l'animation
    Write-Output "$nom : $(Get-Releve)"
    if (Test-Sortie) { Save-Bas $nom }
    # Échap seulement si la barre a le clavier : il irait sinon au programme de l'auteur.
    if ([Mesure.Natif]::GetForegroundWindow() -eq (Get-Barre)) { Send-Touches 0x1B }
    [void][Mesure.Natif]::SetForegroundWindow($devant)
}

if (Get-Process abysse, abysse-garde -ErrorAction SilentlyContinue) { throw 'Abysse tourne déjà' }
$avant = (& $garde --etat) -join ' '
if ($avant -notmatch '^vue=Visible .* fichier=non$') { throw "départ inattendu : $avant" }
Write-Output "départ : $avant"
Test-Remontee 'temoin'
Start-Sleep -Seconds 2

$abysse = $null
$ecarts = 0
try {
    $infos = New-Object Diagnostics.ProcessStartInfo $programme, '--masquer-barre'
    $infos.UseShellExecute = $false
    $infos.CreateNoWindow = $true
    $abysse = [Diagnostics.Process]::Start($infos)
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-Releve) -notmatch '^masquée=oui') {
        if ($abysse.HasExited -or $attente.Elapsed.TotalSeconds -gt 12) { throw 'barre non masquée au départ' }
        Start-Sleep -Milliseconds 50
    }
    $chrono = [Diagnostics.Stopwatch]::StartNew()
    $essais = @([int]($Secondes / 4), [int]($Secondes / 2), [int]($Secondes * 3 / 4))
    $fait = 0; $releves = 0; $dernier = ''
    while ($chrono.Elapsed.TotalSeconds -lt $Secondes) {
        $releve = Get-Releve
        $releves++
        if ($releve -notmatch '^masquée=oui') { $ecarts++ }
        if ($releve -ne $dernier) { Write-Output ('{0,5:N1} s : {1}' -f $chrono.Elapsed.TotalSeconds, $releve); $dernier = $releve }
        if ($abysse.HasExited) { Write-Output 'Abysse s''est arrêté (raccourci de secours ?)'; $ecarts++; break }
        if ($fait -lt $essais.Count -and $chrono.Elapsed.TotalSeconds -ge $essais[$fait]) {
            $fait++
            Test-Remontee "masquee-$fait"
        }
        Start-Sleep -Milliseconds 100
    }
    Write-Output ('{0} relevés en {1:N0} s, {2} écart(s)' -f $releves, $chrono.Elapsed.TotalSeconds, $ecarts)
} finally {
    if ($abysse -and -not $abysse.HasExited) {
        & $programme --quitter | Out-Null
        # Arrêté de force, son garde rend la barre. Le garde, lui, n'est jamais arrêté ici.
        if (-not $abysse.WaitForExit(12000)) { $abysse.Kill() }
    }
    $rendue = $false
    for ($i = 0; $i -lt 10 -and -not $rendue; $i++) {
        if ($i) { Start-Sleep -Seconds 3 }
        & $garde --rendre | Out-Null
        $rendue = $LASTEXITCODE -eq 0
    }
    if (-not $rendue) { Write-Output "RETOUR NON CONFIRMÉ. À la main : $garde --rendre" }
}
$apres = (& $garde --etat) -join ' '
Write-Output "retour : $apres"
if ($ecarts -or $apres -ne $avant) { exit 1 }
