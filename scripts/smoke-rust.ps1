param([string]$Exe, [string]$Output)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
if (!$Exe) { $Exe = Join-Path $taskRepo 'target\release\dock_box.exe' }
$taskExe = (Resolve-Path -LiteralPath $Exe).Path
if (!$Output) { $Output = Join-Path $taskRepo ('artifacts\rust-smoke-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff')) }
$taskOut = [IO.Path]::GetFullPath($Output)
New-Item -ItemType Directory -Path $taskOut -Force | Out-Null
$taskShell = New-Object -ComObject WScript.Shell
try {
    $taskLink = $taskShell.CreateShortcut((Join-Path $taskOut 'probe.lnk'))
    $taskLink.TargetPath = $taskExe
    $taskLink.Arguments = '--launch-probe "' + (Join-Path $taskOut 'link-probe.json') + '" "快捷方式 参数"'
    $taskLink.WorkingDirectory = $taskOut
    $taskLink.Save()
    [Runtime.InteropServices.Marshal]::FinalReleaseComObject($taskLink) | Out-Null
} finally { [Runtime.InteropServices.Marshal]::FinalReleaseComObject($taskShell) | Out-Null }
$taskApp = Start-Process -FilePath $taskExe -ArgumentList @('--smoke', ('"' + $taskOut + '"')) -WorkingDirectory $taskRepo -WindowStyle Hidden -PassThru
if (!$taskApp.WaitForExit(45000)) {
    # Only stop the exact child we started; never terminate other dock instances.
    $taskApp.Kill()
    throw "Rust desktop regression timed out. Output: $taskOut"
}
$taskApp.Refresh()
if ($taskApp.ExitCode -ne 0) {
    $taskError = Join-Path $taskOut 'error.txt'
    if (Test-Path -LiteralPath $taskError) { Get-Content -LiteralPath $taskError }
    throw "Rust desktop regression failed ($($taskApp.ExitCode)). Output: $taskOut"
}
$taskReport = Get-Content -Raw -LiteralPath (Join-Path $taskOut 'report.json') | ConvertFrom-Json
if ($taskReport.idleRedraws -ne 0 -or $taskReport.dockTopmost) { throw 'Idle redraw or z-order regression.' }
Write-Output ($taskReport | ConvertTo-Json -Depth 8)
Write-Output ('Report: ' + (Join-Path $taskOut 'report.json'))
