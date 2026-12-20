# Optional Media Tools Downloader (go2rtc MIT) invoked during setup if not already present
param(
    [string]$TargetDir = "$env:LOCALAPPDATA\CCTV-Manager\bin"
)
$ErrorActionPreference = "SilentlyContinue"
New-Item -ItemType Directory -Force $TargetDir | Out-Null

$go2rtcOut = Join-Path $TargetDir "go2rtc.exe"
if (-not (Test-Path $go2rtcOut)) {
    $zipPath = Join-Path $env:TEMP "go2rtc_win64.zip"
    Invoke-WebRequest -Uri "https://github.com/AlexxIT/go2rtc/releases/latest/download/go2rtc_win64.zip" -OutFile $zipPath -UseBasicParsing
    if (Test-Path $zipPath) {
        $tmpDir = Join-Path $env:TEMP "go2rtc_extract_tmp"
        Remove-Item $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
        Expand-Archive -Path $zipPath -DestinationPath $tmpDir -Force
        $exe = Get-ChildItem -Path $tmpDir -Filter "*.exe" | Select-Object -First 1
        if ($exe) {
            Copy-Item $exe.FullName $go2rtcOut -Force
        }
        Remove-Item $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item $zipPath -Force
    }
}
