param([Parameter(Mandatory=$true)][string]$Exe, [Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $taskRepo
$taskExe = (Resolve-Path -LiteralPath $Exe).Path
$taskOut = [IO.Path]::GetFullPath($Output)
New-Item -ItemType Directory -Path $taskOut -Force | Out-Null
$taskProfile = Join-Path $taskOut 'profile'
$taskApp = Start-Process -FilePath $taskExe -ArgumentList @('--panel-benchmark', ('"'+$taskOut+'"'), '--profile', ('"'+$taskProfile+'"')) -WorkingDirectory $taskRepo -WindowStyle Hidden -PassThru
try {
    if (!$taskApp.WaitForExit(45000)) {
        $taskApp.Kill()
        throw 'Panel raster benchmark timed out.'
    }
    $taskApp.Refresh()
    if ($taskApp.ExitCode -ne 0) {
        $taskError = Join-Path $taskOut 'error.txt'
        if (Test-Path -LiteralPath $taskError) { Get-Content -LiteralPath $taskError }
        throw "Panel raster benchmark failed ($($taskApp.ExitCode))."
    }
} finally { $taskApp.Dispose() }
$taskPath = Join-Path $taskOut 'panel-benchmark.json'
$taskReport = Get-Content -Raw -LiteralPath $taskPath | ConvertFrom-Json
$taskReport | Add-Member -NotePropertyName executable -NotePropertyValue $taskExe -Force
$taskReport | Add-Member -NotePropertyName sha256 -NotePropertyValue (Get-FileHash -LiteralPath $taskExe -Algorithm SHA256).Hash -Force
$taskReport | Add-Member -NotePropertyName measuredAt -NotePropertyValue ([DateTimeOffset]::Now.ToString('o')) -Force
[IO.File]::WriteAllText($taskPath, ($taskReport | ConvertTo-Json -Depth 12), [Text.UTF8Encoding]::new($false))
$taskReport.results | ForEach-Object { [pscustomobject]@{
    page=$_.page; scale=$_.scale; background=$_.background
    fullRedrawMedianMs=[Math]::Round($_.uncached.medianMs,2)
    cachedMedianMs=[Math]::Round($_.cached.medianMs,2)
    cachedP95Ms=[Math]::Round($_.cached.p95Ms,2)
    pageSwitchCacheMs=[Math]::Round($_.switchCacheMs,2)
    tileBuilds=$_.tileBuilds
} } | Format-Table
Write-Output ('CPU raster benchmark (not on-screen FPS): '+$taskPath)
