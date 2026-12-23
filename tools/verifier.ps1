# Format, clippy et tests. Affiche seulement les échecs et un bilan.
# Usage : ./tools/verifier.ps1
$ErrorActionPreference = 'Continue'
$racine = Split-Path -Parent $PSScriptRoot
Push-Location $racine
$echecs = 0
try {
    $etapes = @(
        @{ Nom = 'format'; Args = 'fmt --all -- --check' },
        @{ Nom = 'clippy'; Args = 'clippy --workspace --all-targets --quiet -- -D warnings' },
        # La fausse barre de `essai-retour.ps1` n'existe qu'avec sa feature.
        @{ Nom = 'clippy, fausse barre'; Args = 'clippy --workspace --all-targets --all-features --quiet -- -D warnings' },
        @{ Nom = 'tests';  Args = 'test --workspace --quiet' }
    )
    foreach ($etape in $etapes) {
        $duree = [Diagnostics.Stopwatch]::StartNew()
        # cmd réunit les deux sorties : PowerShell 5.1 transforme sinon stderr en erreurs.
        $sortie = cmd /c "cargo $($etape.Args) 2>&1"
        $code = $LASTEXITCODE
        $secondes = [math]::Round($duree.Elapsed.TotalSeconds, 1)
        if ($code -eq 0) {
            $detail = ''
            if ($etape.Nom -eq 'tests') {
                $reussis = 0
                $sortie | Select-String 'test result: ok\. (\d+) passed' | ForEach-Object { $reussis += [int]$_.Matches[0].Groups[1].Value }
                $detail = " ($reussis réussis)"
            }
            Write-Output "OK     $($etape.Nom)$detail, $secondes s"
        } else {
            $echecs++
            Write-Output "ÉCHEC  $($etape.Nom), code $code, $secondes s"
            $sortie | Select-Object -Last 60
        }
    }
} finally {
    Pop-Location
}
if ($echecs) { exit 1 }
