# Mesure si l'espace réservé en bord d'écran reste après une mort brutale du programme qui l'a réservé.
#
#   .\tools\mesure-espace.ps1            un espace est réservé en haut de l'écran, rendu proprement, puis le
#                                        programme qui le réserve est tué trois fois. Moins d'une minute.
#   .\tools\mesure-espace.ps1 -Rendre    rend un espace resté réservé en haut (script lui-même tué, par exemple).
#
# Abysse n'est pas utilisé et la barre des tâches n'est pas touchée. Les fenêtres agrandies peuvent se
# redimensionner brièvement. Le script n'arrête que les processus qu'il a lancés.
# Code de sortie : 0 mesure faite et zone de travail d'origine revenue ; 1 sinon ; 2 départ anormal, rien de fait.
param(
    [switch]$Rendre,
    [ValidateSet('mesure', 'barre')][string]$Etape = 'mesure',
    [int]$Parent = 0,
    [string]$Signal = '',
    [ValidateRange(8, 200)][int]$Hauteur = 40,
    [ValidateRange(2, 30)][int]$Attente = 10
)

$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

public static class Espace
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Cadre { public int G, H, D, B; }

    [StructLayout(LayoutKind.Sequential)]
    struct Donnees { public int Taille; public IntPtr Fenetre; public uint Message, Bord; public Cadre C; public IntPtr Valeur; }

    [StructLayout(LayoutKind.Sequential)]
    struct Msg { public IntPtr Fenetre; public uint Message; public IntPtr W, L; public uint Temps; public int X, Y; }

    [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint message, ref Donnees d);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr contexte);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int indice);
    [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW", SetLastError = true)]
    static extern bool SystemParametersInfo(uint action, uint p, ref Cadre c, uint drapeaux);
    [DllImport("user32.dll", EntryPoint = "CreateWindowExW", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateWindowEx(uint ex, string classe, string titre, uint style, int x, int y, int l, int h,
        IntPtr parent, IntPtr menu, IntPtr instance, IntPtr p);
    [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr f);
    [DllImport("user32.dll")] static extern bool MoveWindow(IntPtr f, int x, int y, int l, int h, bool redessine);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr f);
    [DllImport("user32.dll", EntryPoint = "PeekMessageW")]
    static extern bool PeekMessage(out Msg m, IntPtr f, uint min, uint max, uint retrait);
    [DllImport("user32.dll", EntryPoint = "DispatchMessageW")] static extern IntPtr DispatchMessage(ref Msg m);

    const uint ABM_NEW = 0, ABM_REMOVE = 1, ABM_QUERYPOS = 2, ABM_SETPOS = 3, ABE_TOP = 1;
    const uint WM_APP = 0x8000;

    // Tout est lu et écrit en pixels réels.
    static void PixelsReels() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }

    static Donnees Nouvelles(IntPtr f)
    {
        var d = new Donnees();
        d.Taille = Marshal.SizeOf(typeof(Donnees));
        d.Fenetre = f;
        return d;
    }

    public static Cadre Zone()
    {
        PixelsReels();
        var c = new Cadre();
        if (!SystemParametersInfo(0x30, 0, ref c, 0)) throw new System.ComponentModel.Win32Exception();
        return c;
    }

    // SPIF_SENDCHANGE seul : rien n'est écrit dans le profil de l'utilisateur.
    public static bool EcrireZone(Cadre c) { PixelsReels(); return SystemParametersInfo(0x2F, 0, ref c, 2); }

    public static IntPtr Reserver(int hauteur)
    {
        PixelsReels();
        int largeur = GetSystemMetrics(0);
        // WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP | WS_VISIBLE : visible, sans prendre le clavier.
        IntPtr f = CreateWindowEx(0x08000080, "Static", "Abysse : mesure", 0x90000000, 0, 0, largeur, hauteur,
            IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (f == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
        var d = Nouvelles(f);
        d.Message = WM_APP;
        if (SHAppBarMessage(ABM_NEW, ref d) == UIntPtr.Zero) { DestroyWindow(f); throw new Exception("ABM_NEW refusé"); }
        d.Bord = ABE_TOP;
        d.C.G = 0; d.C.H = 0; d.C.D = largeur; d.C.B = hauteur;
        SHAppBarMessage(ABM_QUERYPOS, ref d);
        d.C.B = d.C.H + hauteur;
        SHAppBarMessage(ABM_SETPOS, ref d);
        MoveWindow(f, d.C.G, d.C.H, d.C.D - d.C.G, d.C.B - d.C.H, true);
        return f;
    }

    public static void Retirer(IntPtr f) { var d = Nouvelles(f); SHAppBarMessage(ABM_REMOVE, ref d); }

    public static void Fermer(IntPtr f) { Retirer(f); DestroyWindow(f); }

    // Tient la fenêtre en vie jusqu'au signal, ou jusqu'à la fin du script qui l'a lancée.
    public static void Tenir(string signal, int parent)
    {
        using (var s = EventWaitHandle.OpenExisting(signal))
        using (var p = Process.GetProcessById(parent))
        {
            Msg m;
            while (!s.WaitOne(30) && !p.HasExited)
                while (PeekMessage(out m, IntPtr.Zero, 0, 0, 1)) DispatchMessage(ref m);
        }
    }
}
'@

# --- Processus enfant : réserve l'espace, annonce sa fenêtre, puis attend.
if ($Etape -eq 'barre') {
    $fenetre = [Espace]::Reserver($Hauteur)
    try {
        [Console]::Out.WriteLine($fenetre.ToInt64())
        [Console]::Out.Flush()
        [Espace]::Tenir($Signal, $Parent)
    } finally {
        [Espace]::Fermer($fenetre)
    }
    exit 0
}

function Get-Zone {
    $z = [Espace]::Zone()
    "$($z.G),$($z.H),$($z.D),$($z.B)"
}

# Attend la zone voulue. Rend le délai en millisecondes, ou -1 si elle n'est pas venue à temps.
function Wait-Zone([string]$Voulue, [int]$Delai) {
    $montre = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ((Get-Zone) -eq $Voulue) { return [int]$montre.ElapsedMilliseconds }
        Start-Sleep -Milliseconds 50
    } while ($montre.ElapsedMilliseconds -lt $Delai)
    return -1
}

# Une réserve neuve, aussitôt retirée : Explorer refait son calcul.
function Invoke-Recalcul { [Espace]::Fermer([Espace]::Reserver($Hauteur)) }

# Toutes les façons de rendre, dans l'ordre, jusqu'à ce que la zone soit revenue.
function Restore-Zone($Origine, [string]$Texte, [IntPtr]$Morte) {
    if ($Morte -ne [IntPtr]::Zero) { [Espace]::Retirer($Morte) }
    if ((Wait-Zone $Texte 1000) -ge 0) { return $true }
    Invoke-Recalcul
    if ((Wait-Zone $Texte 1000) -ge 0) { return $true }
    [void][Espace]::EcrireZone($Origine)
    return (Wait-Zone $Texte 1000) -ge 0
}

if ($Rendre) {
    # La mesure ne part que si rien n'est réservé en haut : la zone d'origine a donc toujours son haut à 0.
    $origine = [Espace]::Zone()
    "Zone de travail avant : $(Get-Zone)"
    $origine.H = 0
    $ok = Restore-Zone $origine "$($origine.G),0,$($origine.D),$($origine.B)" ([IntPtr]::Zero)
    "Zone de travail après : $(Get-Zone)"
    if ($ok) { exit 0 } else { exit 1 }
}

$origine = [Espace]::Zone()
$texte = Get-Zone
"Zone de travail d'origine : $texte (gauche,haut,droite,bas, en pixels réels)"
if ($origine.H -ne 0) {
    'Un espace est déjà réservé en haut : la mesure ne serait pas nette. Rien n''a été fait.'
    exit 2
}

$script:enfant = $null
$script:signalEnfant = $null
$script:morte = [IntPtr]::Zero

function Start-Reserve {
    $nom = 'Local\abysse-mesure-espace-' + [guid]::NewGuid().ToString('N')
    $script:signalEnfant = New-Object Threading.EventWaitHandle($false, 'ManualReset', $nom)
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = (Get-Process -Id $PID).Path
    $info.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Etape barre " +
        "-Parent $PID -Signal $nom -Hauteur $Hauteur"
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $script:enfant = [Diagnostics.Process]::Start($info)
    $ligne = $script:enfant.StandardOutput.ReadLineAsync()
    if (-not $ligne.Wait(20000) -or -not $ligne.Result) { throw 'Le programme de réserve n''a pas démarré.' }
    $script:morte = [IntPtr][int64]$ligne.Result
    if ((Wait-Zone "0,$Hauteur,$($origine.D),$($origine.B)" 3000) -lt 0) {
        throw "L'espace n'a pas été réservé : zone $(Get-Zone)."
    }
}

function Stop-Reserve {
    if ($script:enfant -and -not $script:enfant.HasExited) {
        [void]$script:signalEnfant.Set()
        if (-not $script:enfant.WaitForExit(5000)) { $script:enfant.Kill(); $script:enfant.WaitForExit() }
    }
}

$rendu = $false
$fait = $false
try {
    # Le retour d'abord : sans lui, aucune mort brutale n'est provoquée.
    Start-Reserve
    "Fermeture propre : zone réservée $(Get-Zone)"
    Stop-Reserve
    $ms = Wait-Zone $texte 3000
    if ($ms -lt 0) { throw "La fermeture propre n'a pas rendu l'espace : zone $(Get-Zone)." }
    "Fermeture propre : espace rendu, $ms ms après la fin du programme"

    $facons = @(
        @{ Nom = 'ABM_REMOVE avec la fenêtre morte'; Action = { [Espace]::Retirer($script:morte) } }
        @{ Nom = 'réserve neuve aussitôt retirée'; Action = { Invoke-Recalcul } }
        @{ Nom = 'SPI_SETWORKAREA'; Action = { [void][Espace]::EcrireZone($origine) } }
    )
    foreach ($facon in $facons) {
        Start-Reserve
        $script:enfant.Kill()
        $script:enfant.WaitForExit()
        $seul = Wait-Zone $texte ($Attente * 1000)
        $existe = [Espace]::IsWindow($script:morte)
        if ($seul -ge 0) {
            "Mort brutale : espace rendu tout seul après $seul ms (fenêtre encore là : $existe)"
        } else {
            "Mort brutale : espace TOUJOURS réservé après $Attente s, zone $(Get-Zone) (fenêtre encore là : $existe)"
            & $facon.Action
            $ms = Wait-Zone $texte 3000
            if ($ms -ge 0) { "  $($facon.Nom) : rendu en $ms ms" }
            else { "  $($facon.Nom) : SANS EFFET, zone $(Get-Zone)" }
        }
        # Un nouveau calcul d'Explorer ne doit pas faire revenir la réserve du programme mort.
        Invoke-Recalcul
        if ((Wait-Zone $texte 1500) -ge 0) { '  nouveau calcul d''Explorer : la zone reste celle d''origine' }
        else {
            "  nouveau calcul d'Explorer : la réserve morte REVIENT, zone $(Get-Zone)"
            if (-not (Restore-Zone $origine $texte $script:morte)) { throw 'Espace impossible à rendre.' }
        }
    }
    $fait = $true
} finally {
    Stop-Reserve
    $rendu = ((Get-Zone) -eq $texte) -or (Restore-Zone $origine $texte $script:morte)
    if ($rendu) { "Zone de travail finale : $(Get-Zone), identique à l'origine" }
    else { "ATTENTION : zone de travail finale $(Get-Zone), au lieu de $texte. Lancer : .\tools\mesure-espace.ps1 -Rendre" }
}
if ($fait -and $rendu) { exit 0 } else { exit 1 }
