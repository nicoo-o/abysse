# Rejoue les arrêts possibles d'Abysse et contrôle que la barre des tâches revient à chaque fois.
# Usage : ./tools/essai-retour.ps1          fausse barre, sans effet sur le bureau
#         ./tools/essai-retour.ps1 -Vraie   VRAIE barre : seulement avec l'accord de l'auteur, panneau Terminal
# Le raccourci de secours est simulé au clavier. Le script n'arrête que les processus qu'il a lancés.
param([switch]$Vraie)
$ErrorActionPreference = 'Stop'
$racine = Split-Path -Parent $PSScriptRoot
$chrono = [Diagnostics.Stopwatch]::StartNew()

Add-Type -Namespace Essai -Name Natif -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte touche, byte code, uint options, UIntPtr extra);
[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr processus);
'@

function Invoke-Cargo([string]$arguments) {
    # cmd réunit les deux sorties : PowerShell 5.1 transforme sinon stderr en erreurs.
    $sortie = cmd /c "cargo $arguments 2>&1"
    if ($LASTEXITCODE -ne 0) { $sortie | Select-Object -Last 40; throw "cargo $arguments : code $LASTEXITCODE" }
}

function Start-Programme([string]$chemin, [string]$arguments) {
    $infos = New-Object Diagnostics.ProcessStartInfo $chemin, $arguments
    $infos.UseShellExecute = $false
    $infos.CreateNoWindow = $true
    $processus = [Diagnostics.Process]::Start($infos)
    [void]$script:lances.Add($processus)
    $processus
}

function Get-Etat { (& $garde --etat) -join ' ' }

function Wait-Vrai([string]$attendu, [scriptblock]$condition, [int]$secondes = 12) {
    $limite = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $condition)) {
        if ($limite.Elapsed.TotalSeconds -gt $secondes) { throw "attendu : $attendu ; obtenu : $(Get-Etat)" }
        Start-Sleep -Milliseconds 50
    }
}

function Get-Garde([Diagnostics.Process]$abysse, [int]$sauf = 0) {
    $trouve = Get-CimInstance Win32_Process -Filter "Name='abysse-garde.exe' AND ParentProcessId=$($abysse.Id)" |
        Where-Object { $_.ProcessId -ne $sauf } | Select-Object -First 1
    if ($trouve) {
        $processus = Get-Process -Id $trouve.ProcessId -ErrorAction SilentlyContinue
        if ($processus) { [void]$script:lances.Add($processus); $processus }
    }
}

function Start-Masquage {
    $abysse = Start-Programme $programme '--masquer-barre'
    Wait-Vrai 'barre masquée' { (Get-Etat) -match '^vue=Masquee etat=[13] fichier=oui$' }
    $gardien = Get-Garde $abysse
    if (-not $gardien) { throw 'aucun garde vivant' }
    @{ Abysse = $abysse; Garde = $gardien }
}

function Send-Raccourci {
    $touches = 0x11, 0x12, 0x10, 0x7A   # Ctrl, Alt, Maj, F11
    foreach ($t in $touches) { [Essai.Natif]::keybd_event($t, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($touches)
    foreach ($t in $touches) { [Essai.Natif]::keybd_event($t, 0, 2, [UIntPtr]::Zero) }
}

function Wait-Fin([Diagnostics.Process]$processus, [string]$nom) {
    if (-not $processus.WaitForExit(12000)) { throw "$nom ne s'arrête pas" }
}

$cas = [ordered]@{
    'fermeture normale' = {
        $p = Start-Masquage
        & $programme --quitter | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "--quitter : code $LASTEXITCODE" }
        Wait-Fin $p.Abysse 'Abysse'
        if ($p.Abysse.ExitCode -ne 0) { throw "Abysse : code $($p.Abysse.ExitCode)" }
        Wait-Fin $p.Garde 'le garde'
    }
    'arrêt forcé d''Abysse' = {
        $p = Start-Masquage
        $p.Abysse.Kill()
        Wait-Fin $p.Garde 'le garde'
    }
    'arrêt forcé du garde' = {
        $p = Start-Masquage
        $p.Garde.Kill()
        $script:nouveau = $null
        Wait-Vrai 'garde relancé' { $script:nouveau = Get-Garde $p.Abysse $p.Garde.Id; $script:nouveau }
        # Le garde relancé doit protéger autant que le premier. Son événement « prêt » suit de peu son lancement.
        Start-Sleep -Milliseconds 500
        if ((Get-Etat) -notmatch '^vue=Masquee .* fichier=oui$') { throw "barre plus masquée : $(Get-Etat)" }
        $p.Abysse.Kill()
        Wait-Fin $script:nouveau 'le garde relancé'
    }
    'arrêt forcé des deux, puis lancement' = {
        $p = Start-Masquage
        $p.Garde.Kill()
        $p.Abysse.Kill()
        Start-Sleep -Milliseconds 700
        # Sans cette vérification, un garde relancé juste avant la mort d'Abysse ferait réussir le cas à tort.
        if ((Get-Etat) -notmatch '^vue=Masquee .* fichier=oui$') { throw "non concluant, barre déjà rendue : $(Get-Etat)" }
        & $programme | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "relance : code $LASTEXITCODE" }
    }
    'raccourci de secours' = {
        $p = Start-Masquage
        Send-Raccourci
        Wait-Fin $p.Abysse 'Abysse'
        Wait-Fin $p.Garde 'le garde'
    }
    'raccourci, Abysse figé' = {
        $p = Start-Masquage
        [void][Essai.Natif]::NtSuspendProcess($p.Abysse.Handle)
        Send-Raccourci
        Wait-Vrai 'barre rendue, Abysse figé' { (Get-Etat) -eq $avant }
        if ($p.Abysse.HasExited) { throw 'Abysse n''était pas figé' }
        $p.Abysse.Kill()
        Wait-Fin $p.Garde 'le garde'
    }
}

$echecs = 0
$numero = 0
Push-Location $racine
try {
    if ($Vraie) {
        Invoke-Cargo 'build --release --quiet'
        $sortie = Join-Path $racine 'target\release'
        $origines = @($null)
    } else {
        # Dossier à part : ces programmes ne connaissent que la fausse barre et ne se mélangent pas aux vrais.
        Invoke-Cargo 'build --quiet --target-dir target/essai -p abysse -p abysse-garde --features abysse/barre-factice,abysse-garde/barre-factice'
        Invoke-Cargo 'build --quiet --target-dir target/essai -p abysse-systeme --example fausse_barre --features barre-factice'
        $sortie = Join-Path $racine 'target\essai\debug'
        $origines = 0, 1
    }
    $programme = Join-Path $sortie 'abysse.exe'
    $garde = Join-Path $sortie 'abysse-garde.exe'

    foreach ($origine in $origines) {
        foreach ($nom in $cas.Keys) {
            $numero++
            $lances = New-Object Collections.ArrayList
            $titre = if ($Vraie) { $nom } else { "$nom (origine $origine)" }
            try {
                if (-not $Vraie) {
                    $env:ABYSSE_ESSAI_NOM = "$PID-$numero"
                    $env:ABYSSE_ESSAI_DOSSIER = Join-Path $racine "target\essai-retour\$PID-$numero"
                    # Preuve que ces programmes ne voient pas la vraie barre.
                    if ((Get-Etat) -notmatch '^vue=Absente ') { throw "la vraie barre est visible de l'essai : $(Get-Etat)" }
                    [void](Start-Programme (Join-Path $sortie 'examples\fausse_barre.exe') "$origine")
                    Wait-Vrai 'fausse barre' { (Get-Etat) -eq "vue=Visible etat=$origine fichier=non" }
                }
                $avant = Get-Etat
                if ($avant -notmatch '^vue=Visible .* fichier=non$') { throw "départ inattendu : $avant" }
                & $cas[$nom]
                Wait-Vrai "retour à « $avant »" { (Get-Etat) -eq $avant }
                Write-Output "OK     $titre : $avant"
            } catch {
                $echecs++
                Write-Output "ÉCHEC  $titre : $($_.Exception.Message)"
                if (-not $Vraie) {
                    $journal = Join-Path $env:ABYSSE_ESSAI_DOSSIER 'journal.txt'
                    if (Test-Path $journal) { Get-Content $journal -Encoding UTF8 | Select-Object -Last 15 }
                }
            } finally {
                # Dernier recours, sans effet si tout s'est bien passé. La fausse barre s'arrête après.
                $rendue = $false
                $essais = if ($Vraie) { 10 } else { 1 }
                for ($i = 0; $i -lt $essais -and -not $rendue; $i++) {
                    if ($i) { Start-Sleep -Seconds 3 }
                    & $garde --rendre | Out-Null
                    $rendue = $LASTEXITCODE -eq 0
                }
                foreach ($processus in $lances) {
                    if ($processus.HasExited) { continue }
                    # Lui seul réessaie encore : l'arrêter laisserait la vraie barre masquée.
                    if ($Vraie -and -not $rendue -and $processus.ProcessName -eq 'abysse-garde') {
                        Write-Output "RETOUR NON CONFIRMÉ : le garde ($($processus.Id)) continue. À la main : $garde --rendre"
                        continue
                    }
                    $processus.Kill()
                }
            }
            if ($Vraie -and $echecs) { break }
        }
    }
} finally {
    Remove-Item Env:ABYSSE_ESSAI_NOM, Env:ABYSSE_ESSAI_DOSSIER -ErrorAction SilentlyContinue
    Pop-Location
}
Write-Output "$($numero - $echecs) cas réussis sur $numero, $([math]::Round($chrono.Elapsed.TotalSeconds)) s"
if ($echecs) { exit 1 }
