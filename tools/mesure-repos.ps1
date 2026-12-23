# Mesure Abysse au repos : processeur, réveils du fil d'interface et mémoire, démonstration affichée.
# Usage : ./tools/mesure-repos.ps1 [-Secondes 40]   après `cargo build --release`, une minute en tout
# Ne rien toucher pendant la mesure. 40 s au plus : la démonstration se ferme seule après 60 s.
# Aucune entrée souris ni clavier ; la barre de Windows n'est pas touchée. Retour à tout moment : Ctrl+Alt+Maj+F11.
# Sortie 1 si le processeur atteint 0,1 % d'un cœur, si le fil d'interface se réveille ou si la fermeture échoue.
# Sortie 2 si la mesure est à refaire : la souris a bougé et le dock, qui suit son survol, s'est réveillé.
param([ValidateRange(5, 40)][int]$Secondes = 40)
$ErrorActionPreference = 'Stop'
$programme = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\abysse.exe'

Add-Type -AssemblyName System.Windows.Forms
Add-Type -Namespace Repos -Name Natif -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr classe, string titre);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint processus);
[DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
[DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryThreadCycleTime(IntPtr h, out ulong cycles);
[DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryProcessCycleTime(IntPtr h, out ulong cycles);
public static ulong Cycles(IntPtr processus) {
    ulong c;
    if (!QueryProcessCycleTime(processus, out c)) throw new System.ComponentModel.Win32Exception();
    return c;
}
// Cycles par seconde d'un fil occupé à plein : le meilleur de cinq essais de 200 ms.
public static double Etalon() {
    double meilleur = 0;
    for (int i = 0; i < 5; i++) {
        ulong a, b;
        var chrono = System.Diagnostics.Stopwatch.StartNew();
        if (!QueryThreadCycleTime(GetCurrentThread(), out a)) throw new System.ComponentModel.Win32Exception();
        while (chrono.ElapsedMilliseconds < 200) { }
        if (!QueryThreadCycleTime(GetCurrentThread(), out b)) throw new System.ComponentModel.Win32Exception();
        meilleur = System.Math.Max(meilleur, (b - a) / chrono.Elapsed.TotalSeconds);
    }
    return meilleur;
}
'@

# Réveils (changements de contexte) de chaque fil depuis sa création. Un fil qui ne se réveille pas ne dessine pas.
function Get-Reveils([int]$processus) {
    $fils = @{}
    $releve = (New-Object Diagnostics.PerformanceCounterCategory 'Thread').ReadCategory()
    foreach ($fil in $releve['ID Thread'].Values) {
        $nom = $fil.InstanceName
        if ($nom -notlike 'abysse/*' -or $releve['ID Process'][$nom].RawValue -ne $processus) { continue }
        $fils[[int]$fil.RawValue] = [long]$releve['Context Switches/sec'][$nom].RawValue
    }
    $fils
}

if (Get-Process abysse -ErrorAction SilentlyContinue) { throw 'Abysse tourne déjà' }
# Le temps processeur de Windows avance par pas de 15,6 ms, soit 0,04 % sur 40 s : trop grossier pour un seuil de 0,1 %.
$etalon = [Repos.Natif]::Etalon()
$infos = New-Object Diagnostics.ProcessStartInfo $programme, '--demonstration'
$infos.UseShellExecute = $false
$infos.CreateNoWindow = $true
$abysse = [Diagnostics.Process]::Start($infos)
try {
    $attente = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($abysse.HasExited) { throw "Abysse s'est arrêté, code $($abysse.ExitCode)" }
        if ($attente.Elapsed.TotalSeconds -gt 7) { throw 'dock de démonstration non affiché' }
        Start-Sleep -Milliseconds 50
        $dock = [Repos.Natif]::FindWindowW([IntPtr]::Zero, 'Abysse, dock de démonstration')
    } until ($dock -ne [IntPtr]::Zero -and [Repos.Natif]::IsWindowVisible($dock))
    $possesseur = [uint32]0
    $interface = [int][Repos.Natif]::GetWindowThreadProcessId($dock, [ref]$possesseur)
    if ($possesseur -ne $abysse.Id) { throw 'le dock trouvé n''est pas celui du programme lancé' }
    Start-Sleep -Seconds 2   # fin de l'apparition

    $souris = [Windows.Forms.Cursor]::Position
    $sourisBouge = $false
    $reveilsAvant = Get-Reveils $abysse.Id
    $avant = [Repos.Natif]::Cycles($abysse.Handle)
    $chrono = [Diagnostics.Stopwatch]::StartNew()
    while ($chrono.Elapsed.TotalSeconds -lt $Secondes) {
        Start-Sleep -Milliseconds 200
        if ([Windows.Forms.Cursor]::Position -ne $souris) { $sourisBouge = $true }
    }
    $abysse.Refresh()
    if ($abysse.HasExited) { throw 'Abysse s''est arrêté pendant la mesure' }
    $processeur = ([Repos.Natif]::Cycles($abysse.Handle) - $avant) / $etalon * 1000
    $duree = $chrono.Elapsed.TotalSeconds
    $prives = $abysse.PrivateMemorySize64 / 1MB
    $vive = $abysse.WorkingSet64 / 1MB
    $reveilsApres = Get-Reveils $abysse.Id
    if ([Windows.Forms.Cursor]::Position -ne $souris) { $sourisBouge = $true }
    if ($abysse.HasExited) { throw 'Abysse s''est arrêté pendant le relevé des réveils' }
    if (-not $reveilsAvant.ContainsKey($interface) -or -not $reveilsApres.ContainsKey($interface)) {
        throw 'réveils du fil d''interface illisibles'
    }

    $part = $processeur / ($duree * 10)
    $interfaceReveils = $reveilsApres[$interface] - $reveilsAvant[$interface]
    $ecarts = @($reveilsApres.Keys | ForEach-Object { $reveilsApres[$_] - [long]$reveilsAvant[$_] } | Sort-Object -Descending)
    $total = ($ecarts | Measure-Object -Sum).Sum
    Write-Output ('durée : {0:N1} s' -f $duree)
    Write-Output ('processeur : {0:N1} ms, {1:N3} % d''un cœur' -f $processeur, $part)
    Write-Output "réveils : $interfaceReveils pour le fil d'interface, $total pour les $($reveilsApres.Count) fils (les plus actifs : $($ecarts[0..4] -join ', '))"
    Write-Output ('mémoire : {0:N1} Mo privés, {1:N1} Mo en mémoire vive' -f $prives, $vive)
    Write-Output "souris : $(if ($sourisBouge) { 'a bougé' } else { 'immobile' })"
} finally {
    $fin = 'seule'
    if (-not $abysse.HasExited) {
        & $programme --quitter | Out-Null
        $fin = 'par --quitter'
        if (-not $abysse.WaitForExit(5000)) { $abysse.Kill(); $fin = 'forcée' }
    }
    $abysse.WaitForExit()
    Write-Output "fermeture $fin : code $($abysse.ExitCode)"
}
if ($abysse.ExitCode -ne 0) { exit 1 }
if ($sourisBouge -and $interfaceReveils -ne 0) {
    Write-Output 'MESURE À REFAIRE : la souris a bougé et le dock s''est réveillé.'
    exit 2
}
if ($part -ge 0.1 -or $interfaceReveils -ne 0) { exit 1 }
