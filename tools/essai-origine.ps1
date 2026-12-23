# Rejoue les six cas de essai-retour.ps1 en partant d'une barre SANS masquage automatique, puis remet le réglage.
# Usage : ./tools/essai-origine.ps1          teste seulement le retour du réglage, sur une fausse barre
#         ./tools/essai-origine.ps1 -Vraie   VRAIE barre : seulement avec l'accord de l'auteur, panneau Terminal
# L'état d'origine est écrit avant tout changement. Si ce script est tué, un veilleur caché remet le réglage.
param([switch]$Vraie, [ValidateSet('', 'bascule', 'veille')][string]$Etape = '', [int]$Parent)
$ErrorActionPreference = 'Stop'
$racine = Split-Path -Parent $PSScriptRoot
$sortie = Join-Path $racine $(if ($Vraie) { 'target\release' } else { 'target\essai\debug' })
$programme = Join-Path $sortie 'abysse.exe'
$garde = Join-Path $sortie 'abysse-garde.exe'
$dossier = if ($Vraie) { Join-Path $racine 'target\essai-origine' } else { $env:ABYSSE_ESSAI_DOSSIER }

Add-Type -Namespace Origine -Name Natif -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Donnees {
    public int Taille; public IntPtr Fenetre; public uint Message, Bord; public int G, H, D, B; public IntPtr Valeur; }
[DllImport("shell32.dll")] public static extern UIntPtr SHAppBarMessage(uint message, ref Donnees donnees);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string classe, string titre);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SetPropW(IntPtr h, string nom, IntPtr valeur);
'@

function Get-Etat { (& $garde --etat) -join ' ' }

function Set-Etat([int]$etat) {
    if (-not $Vraie) {
        $barre = [Origine.Natif]::FindWindowW([NullString]::Value, 'Fausse barre')
        [void][Origine.Natif]::SetPropW($barre, 'AbysseEtat', [IntPtr]$etat)
        return
    }
    $donnees = New-Object Origine.Natif+Donnees
    $donnees.Taille = [Runtime.InteropServices.Marshal]::SizeOf($donnees)
    $donnees.Fenetre = [Origine.Natif]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
    $donnees.Valeur = [IntPtr]$etat
    [void][Origine.Natif]::SHAppBarMessage(10, [ref]$donnees)   # ABM_SETSTATE
}

function Wait-Etat([string]$attendu, [int]$secondes = 5) {
    $limite = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-Etat) -ne $attendu) {
        if ($limite.Elapsed.TotalSeconds -gt $secondes) { return $false }
        Start-Sleep -Milliseconds 100
    }
    $true
}

# Rend d'abord une barre encore masquée, puis le réglage. Le fichier ne part qu'après relecture.
function Restore-Origine {
    if (-not (Test-Path $fichier)) { return }
    $origine = [int](Get-Content $fichier)
    for ($i = 0; $i -lt 10; $i++) {
        if ($i) { Start-Sleep -Seconds 3 }
        if ((Get-Etat) -notmatch 'fichier=non$') { & $programme --quitter | Out-Null }
        & $garde --rendre | Out-Null
        if ($LASTEXITCODE -ne 0) { continue }
        Set-Etat $origine
        if (Wait-Etat "vue=Visible etat=$origine fichier=non") { Remove-Item $fichier; return }
    }
    Write-Output "RÉGLAGE NON REMIS : Paramètres, Personnalisation, Barre des tâches, « Masquer automatiquement »"
}

function Start-Etape([string]$arguments) {
    $commande = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" $arguments"
    Start-Process powershell.exe $commande -WindowStyle Hidden -PassThru
}

# Une étape de plus que l'essai, sur la fausse barre : le script va au bout, puis le script est tué barre masquée.
function Test-Retour {
    & (Join-Path $PSScriptRoot 'essai-retour.ps1') | Select-Object -Last 1   # compile aussi les programmes d'essai
    if ($LASTEXITCODE) { throw 'essai-retour.ps1 a échoué' }
    $env:ABYSSE_ESSAI_NOM = "origine-$PID"
    $env:ABYSSE_ESSAI_DOSSIER = Join-Path $racine "target\essai-origine\$PID"
    [void](New-Item -ItemType Directory -Force $env:ABYSSE_ESSAI_DOSSIER)
    $barre = Start-Process (Join-Path $sortie 'examples\fausse_barre.exe') '1' -WindowStyle Hidden -PassThru
    $avant = 'vue=Visible etat=1 fichier=non'
    try {
        if (-not (Wait-Etat $avant)) { throw "départ inattendu : $(Get-Etat)" }
        foreach ($tue in $false, $true) {
            $essai = Start-Etape '-Etape bascule'
            $vu0 = Wait-Etat 'vue=Visible etat=0 fichier=non' 15
            $masquee = $false
            $limite = [Diagnostics.Stopwatch]::StartNew()
            while (-not $masquee -and $limite.Elapsed.TotalSeconds -lt 10) { $masquee = (Get-Etat) -match '^vue=Masquee .* fichier=oui$' }
            if ($tue) { $essai.Kill() }
            [void]$essai.WaitForExit(20000)
            $rendu = Wait-Etat $avant 20
            $limite.Restart()
            $temoin = Join-Path $env:ABYSSE_ESSAI_DOSSIER 'origine.txt'
            while ((Test-Path $temoin) -and $limite.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 100 }
            $efface = -not (Test-Path $temoin)
            $bon = $vu0 -and $masquee -and $rendu -and $efface
            $titre = if ($tue) { 'script tué, barre masquée' } else { 'script mené au bout' }
            Write-Output "$(if ($bon) { 'OK    ' } else { 'ÉCHEC ' }) $titre : état 0 vu=$vu0 masquée=$masquee rendu=$rendu fichier effacé=$efface"
            if (-not $bon) { throw "retour du réglage non prouvé : $(Get-Etat)" }
        }
    } finally {
        & $programme --quitter | Out-Null
        if (-not $barre.HasExited) { $barre.Kill() }
        Remove-Item Env:ABYSSE_ESSAI_NOM, Env:ABYSSE_ESSAI_DOSSIER
    }
}

if (-not $Vraie -and -not $Etape) { Test-Retour; return }

$fichier = Join-Path $dossier 'origine.txt'
if ($Etape -eq 'veille') {
    Wait-Process -Id $Parent -ErrorAction SilentlyContinue
    Restore-Origine
    return
}

[void](New-Item -ItemType Directory -Force $dossier)
Restore-Origine   # reste d'un essai coupé avec son veilleur
$avant = Get-Etat
if ($avant -notmatch '^vue=Visible etat=1 fichier=non$') { throw "départ inattendu : $avant" }
if ($Vraie -and (Get-Process abysse, abysse-garde -ErrorAction SilentlyContinue)) { throw 'Abysse tourne déjà' }
$echec = $true
try {
    Set-Content $fichier 1
    [void](Start-Etape "$(if ($Vraie) { '-Vraie ' })-Etape veille -Parent $PID")
    Set-Etat 0
    if (-not (Wait-Etat 'vue=Visible etat=0 fichier=non')) { throw "masquage automatique non coupé : $(Get-Etat)" }
    Write-Output 'masquage automatique coupé'
    if ($Vraie) {
        & (Join-Path $PSScriptRoot 'essai-retour.ps1') -Vraie
        $echec = $LASTEXITCODE -ne 0
    } else {
        Start-Sleep -Milliseconds 1500
        $abysse = Start-Process $programme '--masquer-barre' -WindowStyle Hidden -PassThru
        Start-Sleep -Seconds 3
        & $programme --quitter | Out-Null
        [void]$abysse.WaitForExit(12000)
        $echec = $false
    }
} finally {
    Restore-Origine
}
Write-Output "réglage : $avant avant, $(Get-Etat) après"
if ($echec -or (Get-Etat) -ne $avant) { exit 1 }
