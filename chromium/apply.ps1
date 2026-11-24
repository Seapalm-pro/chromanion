param(
    [Parameter(Mandatory)][string] $Source,
    [switch] $Check
)

$ErrorActionPreference = 'Stop'
$requestedPath = (Resolve-Path -LiteralPath $Source).Path
$sourcePath = & git -C $requestedPath rev-parse --show-toplevel
if ($LASTEXITCODE -ne 0 -or -not $sourcePath) { throw 'Checkout Chromium introuvable.' }
$revision = (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'revision.txt')).Trim()
$head = & git -C $sourcePath rev-parse HEAD
if ($LASTEXITCODE -ne 0 -or $head -ne $revision) {
    throw "La révision Chromium attendue est $revision."
}

$patches = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'patches') -Filter '*.patch' -File | Sort-Object Name)
if (-not $patches.Count) { throw 'Série de correctifs vide.' }
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('chromanion-patches-' + [guid]::NewGuid())
$tempIndex = Join-Path $tempDir 'index'
$combined = Join-Path $tempDir 'series.patch'
$previousIndex = $env:GIT_INDEX_FILE
[IO.Directory]::CreateDirectory($tempDir) | Out-Null
try {
    # Les correctifs successifs peuvent modifier les mêmes ressources.
    # Valider la série dans un index privé avant de toucher au checkout.
    try {
        $env:GIT_INDEX_FILE = $tempIndex
        & git -C $sourcePath read-tree $revision
        if ($LASTEXITCODE) { throw "Impossible de lire l'arbre Chromium." }
        foreach ($patch in $patches) {
            & git -C $sourcePath apply --cached --whitespace=error $patch.FullName
            if ($LASTEXITCODE) { throw "Correctif incompatible : $($patch.Name)" }
        }
        & git -C $sourcePath diff --cached --binary --full-index --no-ext-diff "--output=$combined" $revision --
        if ($LASTEXITCODE) { throw 'Impossible de construire le correctif combiné.' }
    } finally {
        $env:GIT_INDEX_FILE = $previousIndex
    }

    # Reconnaître aussi un checkout déjà préparé, y compris ses nouveaux fichiers.
    & git -C $sourcePath apply --reverse --check --index --quiet $combined
    if ($LASTEXITCODE -eq 0) {
        Write-Output 'La série est déjà appliquée.'
        return
    }
    if ($Check) {
        & git -C $sourcePath apply --check --index $combined
    } else {
        & git -C $sourcePath apply --index $combined
    }
    if ($LASTEXITCODE) { throw "Le checkout ne correspond pas à l’état attendu pour cette série." }
    Write-Output ("{0} correctifs validés sur {1}." -f $patches.Count, $revision)
} finally {
    if ([IO.File]::Exists($tempIndex)) { [IO.File]::Delete($tempIndex) }
    if ([IO.File]::Exists($combined)) { [IO.File]::Delete($combined) }
    [IO.Directory]::Delete($tempDir)
}
