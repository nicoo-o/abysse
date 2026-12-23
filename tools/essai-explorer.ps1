# Masque la VRAIE barre, redémarre Explorer si demandé, et relève si la barre recréée est masquée puis bien rendue.
# Usage : ./tools/essai-explorer.ps1 [-Redemarrer]
#         seulement avec l'accord de l'auteur, panneau Terminal, après `cargo build --release`
# Sans -Redemarrer, Explorer n'est pas touché : l'essai vérifie les relevés et le retour.
# Aucune entrée souris ni clavier. Retour à tout moment : Ctrl+Alt+Maj+F11.
param([switch]$Redemarrer)
$ErrorActionPreference = 'Stop'
$sortie = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release'
$programme = Join-Path $sortie 'abysse.exe'
$garde = Join-Path $sortie 'abysse-garde.exe'

Add-Type -Namespace Explorateur -Name Natif -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string classe, string titre);
[DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
[DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint cle, out byte alpha, out uint options);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
'@

function Get-Barre { [Explorateur.Natif]::FindWindowW('Shell_TrayWnd', [NullString]::Value) }

# Processus qui possède la barre, 0 si elle est absente.
function Get-Proprietaire {
    $numero = [uint32]0
    [void][Explorateur.Natif]::GetWindowThreadProcessId((Get-Barre), [ref]$numero)
    [int]$numero
}

# Lecture directe, sans le code d'Abysse.
function Get-Releve {
    $barre = Get-Barre
    if ($barre -eq [IntPtr]::Zero) { return 'barre absente' }
    $styles = [Explorateur.Natif]::GetWindowLongPtr($barre, -20).ToInt64()
    $cle = [uint32]0; $alpha = [byte]0; $options = [uint32]0
    $lu = [Explorateur.Natif]::GetLayeredWindowAttributes($barre, [ref]$cle, [ref]$alpha, [ref]$options)
    if (($styles -band 0x80020) -eq 0x80020 -and $lu -and $alpha -eq 0) { return 'masquée' }
    if ([Explorateur.Natif]::IsWindowVisible($barre)) { 'NON masquée' } else { 'pas encore affichée' }
}

if (Get-Process abysse, abysse-garde -ErrorAction SilentlyContinue) { throw 'Abysse tourne déjà' }
$avant = (& $garde --etat) -join ' '
if ($avant -notmatch '^vue=Visible .* fichier=non$') { throw "départ inattendu : $avant" }
$ancien = Get-Process -Id (Get-Proprietaire)
if ($ancien.ProcessName -ne 'explorer') { throw "la barre appartient à $($ancien.ProcessName)" }
# Fenêtre de copie ou de déplacement de fichiers : l'arrêt d'Explorer l'interromprait.
if ([Explorateur.Natif]::FindWindowW('OperationStatusWindow', [NullString]::Value) -ne [IntPtr]::Zero) {
    throw 'une copie de fichiers est en cours'
}
Write-Output "départ : $avant, Explorer $($ancien.Id)"

$abysse = $null
$reussi = $false
try {
    $infos = New-Object Diagnostics.ProcessStartInfo $programme, '--masquer-barre'
    $infos.UseShellExecute = $false
    $infos.CreateNoWindow = $true
    $abysse = [Diagnostics.Process]::Start($infos)
    $attente = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-Releve) -ne 'masquée') {
        if ($abysse.HasExited -or $attente.Elapsed.TotalSeconds -gt 12) { throw 'barre non masquée au départ' }
        Start-Sleep -Milliseconds 50
    }
    Write-Output 'barre masquée'

    $chrono = [Diagnostics.Stopwatch]::StartNew()
    # Arrêté ainsi, Explorer est relancé par Windows (AutoRestartShell).
    if ($Redemarrer) { $ancien.Kill() }
    $dernier = ''; $relance = $false; $masquee = $null
    while ($chrono.Elapsed.TotalSeconds -lt 40) {
        $t = $chrono.Elapsed.TotalSeconds
        $proprietaire = Get-Proprietaire
        $etat = Get-Releve
        $releve = "$etat (Explorer $proprietaire)"
        if ($releve -ne $dernier) { Write-Output ('{0,6:N2} s : {1}' -f $t, $releve); $dernier = $releve }
        if ($abysse.HasExited) { Write-Output "Abysse s'est arrêté"; break }
        if ($etat -eq 'barre absente' -and $t -gt 15 -and -not $relance) {
            Write-Output 'Explorer relancé par le script'
            Start-Process "$env:windir\explorer.exe"
            $relance = $true
        }
        $attendue = $etat -eq 'masquée' -and $proprietaire -and (($proprietaire -ne $ancien.Id) -eq [bool]$Redemarrer)
        if (-not $attendue) { $masquee = $null } elseif ($null -eq $masquee) { $masquee = $t }
        # Dix secondes sans écart : Explorer a fini de démarrer.
        if ($null -ne $masquee -and $t - $masquee -gt 10) { $reussi = $true; break }
        Start-Sleep -Milliseconds 10
    }
    Write-Output "tenue 10 s : $(if ($reussi) { 'oui' } else { 'NON' })"
} finally {
    if ($abysse -and -not $abysse.HasExited) {
        & $programme --quitter | Out-Null
        # Arrêté de force, son garde rend la barre. Le garde, lui, n'est jamais arrêté ici.
        if (-not $abysse.WaitForExit(12000)) { $abysse.Kill() }
    }
    for ($i = 0; $i -lt 20 -and (Get-Barre) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500 }
    if ((Get-Barre) -eq [IntPtr]::Zero) { Start-Process "$env:windir\explorer.exe"; Start-Sleep -Seconds 5 }
    $rendue = $false
    for ($i = 0; $i -lt 10 -and -not $rendue; $i++) {
        if ($i) { Start-Sleep -Seconds 3 }
        & $garde --rendre | Out-Null
        $rendue = $LASTEXITCODE -eq 0
    }
    if (-not $rendue) { Write-Output "RETOUR NON CONFIRMÉ. À la main : $garde --rendre" }
}
$apres = (& $garde --etat) -join ' '
Write-Output "retour : $apres, barre $(Get-Releve), Explorer $(Get-Proprietaire)"
if (-not $reussi -or $apres -ne $avant) { Write-Output 'ÉCHEC'; exit 1 }
Write-Output 'RÉUSSI'
