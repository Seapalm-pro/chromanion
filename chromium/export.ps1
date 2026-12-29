param(
    [Parameter(Mandatory)][string] $Source,
    [Parameter(Mandatory)][string] $Destination
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Source).Path
$build = Join-Path $root 'out\Chromanion'
$exe = Get-Item -LiteralPath (Join-Path $build 'chrome.exe')
if ($exe.VersionInfo.ProductName -ne 'Chromanion') {
    throw "Le binaire sélectionné doit être un build de Chromanion."
}
$dest = [IO.Path]::GetFullPath($Destination)
if (Test-Path -LiteralPath $dest) { throw "La destination existe déjà : $dest" }

$recipe = Get-Content -Raw -LiteralPath (Join-Path $root 'infra\archive_config\win-archive-rel.json') | ConvertFrom-Json
$bundle = @($recipe.archive_datas | Where-Object { $_.gcs_path -like '*/chrome-win.zip' })
if ($bundle.Count -ne 1) { throw 'Manifeste de distribution Windows inattendu.' }
$files = @($bundle[0].files | Where-Object { $_ -notin @('First Run', 'setup.exe', 'interactive_ui_tests.exe') })
foreach ($glob in $bundle[0].file_globs) {
    $files += @(Get-ChildItem -Path (Join-Path $build $glob) -File -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName.Substring($build.Length + 1) })
}
foreach ($extra in @('snapshot_blob.bin', 'resources\accessibility\reading_mode_gdocs_helper_manifest.json')) {
    if (Test-Path -LiteralPath (Join-Path $build $extra) -PathType Leaf) { $files += $extra }
}
$files = @($files | Sort-Object -Unique)
foreach ($file in $files) {
    if ([IO.Path]::IsPathRooted($file) -or ($file -split '[/\\]') -contains '..') { throw "Chemin invalide : $file" }
    if (-not (Test-Path -LiteralPath (Join-Path $build $file) -PathType Leaf)) { throw "Fichier de distribution absent : $file" }
}
if ($files -notcontains 'locales\en-US.pak' -or $files -notcontains 'locales\fr.pak') { throw 'Locales manquantes.' }

$parent = [IO.Path]::GetDirectoryName($dest)
$stage = Join-Path $parent ('.chromanion-export-' + [guid]::NewGuid())
[IO.Directory]::CreateDirectory($stage) | Out-Null
try {
    foreach ($file in $files) {
        $copy = Join-Path $stage $file
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($copy)) | Out-Null
        [IO.File]::Copy((Join-Path $build $file), $copy)
    }
    & (Join-Path $root 'third_party\cpython3\host\bin\python3.exe') (Join-Path $root 'build\win\set_appcontainer_acls.py') "--dir=$stage"
    if ($LASTEXITCODE) { throw 'Échec de configuration du runtime pour la sandbox Windows.' }
    $resolved = (Resolve-Path -LiteralPath $stage).Path
    if ([IO.Path]::GetDirectoryName($resolved) -ne $parent) { throw 'Répertoire temporaire inattendu.' }
    [IO.Directory]::Move($resolved, $dest)
} finally {
    if (Test-Path -LiteralPath $stage) {
        $resolved = (Resolve-Path -LiteralPath $stage).Path
        if ($resolved -eq $stage -and [IO.Path]::GetDirectoryName($resolved) -eq $parent) {
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
Write-Output (Join-Path $dest 'chrome.exe')
