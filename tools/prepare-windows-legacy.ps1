param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [string]$LibmpvArchive
)

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$root = Split-Path -Parent $PSScriptRoot
$outputDir = Join-Path $root 'dist\windows-legacy-x64'
$archiveName = 'mpv-dev-x86_64-20230917-git-181eddc.7z'
$expectedHash = '75a3640e8baced01da3d6222520e1f5e96c074266c2b2b9c080db5f5e6305b2f'
$sevenZip = Get-Command 7z.exe -ErrorAction SilentlyContinue
if ($sevenZip) { $sevenZip = $sevenZip.Source }
else { $sevenZip = Join-Path $env:ProgramFiles '7-Zip\7z.exe' }
if (!(Test-Path -LiteralPath $sevenZip)) { throw '7-Zip is required to extract libmpv.' }

$temp = Join-Path ([IO.Path]::GetTempPath()) ('streamtube-mpv-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    $download = Join-Path $temp $archiveName
    if ($LibmpvArchive) {
        $archive = (Resolve-Path -LiteralPath $LibmpvArchive).Path
    } else {
        $archive = $download
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri "https://downloads.sourceforge.net/project/mpv-player-windows/libmpv/$archiveName" -OutFile $archive -TimeoutSec 300
    }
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
    if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
    $dll = Join-Path $temp 'libmpv-2.dll'
    if (Test-Path -LiteralPath $dll) { Remove-Item -LiteralPath $dll }
    Remove-Item -LiteralPath $temp
}