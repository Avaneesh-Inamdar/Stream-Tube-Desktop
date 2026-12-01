param([Parameter(Mandatory=$true)][string]$Executable)

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$root = Split-Path -Parent $PSScriptRoot
$outputDir = Join-Path $root 'dist\windows-legacy-x64'
$archiveName = 'mpv-dev-x86_64-20231022-git-6e428c2.7z'
$expectedHash = '0990a7967dcff283b61d0c3fe7d1fb92345e2aafdc14fc83b6ffeec492028ea2'
$sevenZip = Get-Command 7z.exe -ErrorAction SilentlyContinue
if ($sevenZip) { $sevenZip = $sevenZip.Source }
else { $sevenZip = Join-Path $env:ProgramFiles '7-Zip\7z.exe' }
if (!(Test-Path -LiteralPath $sevenZip)) { throw '7-Zip is required to extract libmpv.' }

$temp = Join-Path ([IO.Path]::GetTempPath()) ('streamtube-mpv-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    $archive = Join-Path $temp $archiveName
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri "https://downloads.sourceforge.net/project/mpv-player-windows/libmpv/$archiveName" -OutFile $archive -TimeoutSec 300
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $expectedHash) {
        throw 'The libmpv archive has an unexpected SHA-256 checksum.'
    }
    & $sevenZip e '-y' "-o$temp" $archive 'libmpv-2.dll' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not extract the libmpv archive.' }
    New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $temp 'libmpv-2.dll') -Destination $outputDir
    Copy-Item -LiteralPath $exe -Destination (Join-Path $outputDir 'streamtube.exe')
    Write-Output (Join-Path $outputDir 'streamtube.exe')
} finally {
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive }
    $dll = Join-Path $temp 'libmpv-2.dll'
    if (Test-Path -LiteralPath $dll) { Remove-Item -LiteralPath $dll }
    Remove-Item -LiteralPath $temp
}