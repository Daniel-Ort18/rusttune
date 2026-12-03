$ErrorActionPreference = 'Stop'

$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$manifestPath = Join-Path $projectRoot 'Cargo.toml'
$manifest = Get-Content -LiteralPath $manifestPath -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'No se pudo determinar la versión desde Cargo.toml.'
}
$version = $Matches[1]
$target = 'x86_64-pc-windows-msvc'
$distPath = Join-Path $projectRoot 'dist'
$archivePath = Join-Path $distPath "RustTune-$version-windows-x64.zip"
$stagePath = Join-Path ([System.IO.Path]::GetTempPath()) "RustTune-package-$([guid]::NewGuid().ToString('N'))"

New-Item -ItemType Directory -Path $distPath -Force | Out-Null
Push-Location $projectRoot
try {
    & cargo build --release --target $target --manifest-path $manifestPath
    if ($LASTEXITCODE -ne 0) {
        throw "La compilación de RustTune falló con código $LASTEXITCODE."
    }
}
finally {
    Pop-Location
}

try {
    New-Item -ItemType Directory -Path $stagePath | Out-Null
    $executable = Join-Path $projectRoot "target\$target\release\rusttune.exe"
    if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
        throw "No se encontró el ejecutable compilado: $executable"
    }

    Copy-Item -LiteralPath $executable -Destination $stagePath
    Copy-Item -LiteralPath (Join-Path $projectRoot '.env.example') -Destination $stagePath
    Copy-Item -LiteralPath (Join-Path $projectRoot 'DEPLOYMENT.md') -Destination (Join-Path $stagePath 'README.md')
    Compress-Archive -Path (Join-Path $stagePath '*') -DestinationPath $archivePath -Force
}
finally {
    if (Test-Path -LiteralPath $stagePath -PathType Container) {
        Remove-Item -LiteralPath $stagePath -Recurse -Force
    }
}

Write-Output "Paquete generado: $archivePath"
