param([string]$PackagePath)

$ErrorActionPreference = 'Stop'
$workspace = Split-Path -Parent $PSScriptRoot
$project = Split-Path -Parent $workspace
$archiveName = 'NativeSandbox-Playtest-win-x64.zip'
if (-not $PackagePath) {
    $PackagePath = Join-Path $workspace "dist/$archiveName"
}
$source = Get-Item -LiteralPath $PackagePath
if ($source.PSIsContainer) {
    throw 'Select a packaged Native Sandbox playtest ZIP file.'
}

$release = New-Item -ItemType Directory -Path (Join-Path $project '试玩版') -Force
$runtime = New-Item -ItemType Directory -Path (Join-Path $release.FullName 'runtime') -Force
foreach ($directory in @($release, $runtime)) {
    if ($directory.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
        throw "Use a regular release directory: $($directory.FullName)"
    }
}

$stage = New-Item -ItemType Directory -Path (Join-Path $runtime.FullName ('.stage-' + [guid]::NewGuid().ToString('N')))
$runtimePrefix = $runtime.FullName + [IO.Path]::DirectorySeparatorChar
if (-not $stage.FullName.StartsWith($runtimePrefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'The staging path must be inside the release runtime directory.'
}

try {
    $archive = Join-Path $stage.FullName $archiveName
    Copy-Item -LiteralPath $source.FullName -Destination $archive
    $hash = (Get-FileHash -LiteralPath $archive).Hash
    $version = 'playtest-' + $hash.Substring(0, 16).ToLowerInvariant()
    $installed = Join-Path $runtime.FullName $version
    $sealedArchive = Join-Path $installed $archiveName

    $unpacked = Join-Path $stage.FullName 'unpacked'
    Expand-Archive -LiteralPath $archive -DestinationPath $unpacked
    $package = @(Get-ChildItem -LiteralPath $unpacked -Force)
    if ($package.Count -ne 1 -or -not $package[0].PSIsContainer) {
        throw 'The playtest ZIP should contain one top-level package directory.'
    }
    $packagePath = $package[0].FullName
    $client = Join-Path $packagePath 'engine-client.exe'
    $launchPath = Join-Path $packagePath 'Start.cmd'
    if (-not (Test-Path -LiteralPath $client -PathType Leaf)) {
        throw 'The T0 package is missing engine-client.exe.'
    }
    $launch = Get-Content -LiteralPath $launchPath -Raw -Encoding ascii
    $entry = '(?m)^"%~dp0engine-client\.exe"\r?$'
    if ($launch -notmatch $entry) {
        throw 'The package must use the playtest launcher.'
    }

    if (-not (Test-Path -LiteralPath $installed)) {
        Move-Item -LiteralPath $archive -Destination (Join-Path $packagePath $archiveName)
        Remove-Item -LiteralPath $launchPath
        [IO.Directory]::Move($packagePath, $installed)
    }
    if ((Get-FileHash -LiteralPath $sealedArchive).Hash -ne $hash -or
        -not (Test-Path -LiteralPath (Join-Path $installed 'engine-client.exe') -PathType Leaf)) {
        throw 'The release payload does not match the packaged build.'
    }

    # Switch the entry point after the payload is ready. The launcher keeps worlds in the release root.
    $pending = Join-Path $stage.FullName 'Start.cmd'
    $launch = $launch -replace '"%~dp0engine-client\.exe"', ('"%~dp0runtime\' + $version + '\engine-client.exe"')
    Set-Content -LiteralPath $pending -Value $launch -NoNewline -Encoding ascii
    $current = Join-Path $release.FullName 'Start.cmd'
    [IO.File]::Move($pending, $current, $true)
    Get-Item -LiteralPath $current, $sealedArchive
} finally {
    Remove-Item -LiteralPath $stage.FullName -Recurse -Force
}
