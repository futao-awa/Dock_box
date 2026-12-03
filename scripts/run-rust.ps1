param([switch]$Rebuild)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
$taskExe = Join-Path $taskRepo 'target\release\dock_box.exe'
if ($Rebuild -or !(Test-Path -LiteralPath $taskExe)) {
    & (Join-Path $PSScriptRoot 'rust.ps1') build --release --locked
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
Start-Process -FilePath $taskExe -WorkingDirectory $taskRepo -WindowStyle Hidden
