param([string]$Exe='target/v220/release/dock_box.exe',[string]$Output='artifacts/rust-review-v220/network-final')
$ErrorActionPreference='Stop'
$taskRepo=Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $taskRepo
$taskExe=(Resolve-Path -LiteralPath $Exe).Path
$taskOut=[IO.Path]::GetFullPath((Join-Path $taskRepo $Output))
$taskProbe=Start-Process -FilePath $taskExe -ArgumentList @('--network-probe',('"'+$taskOut+'"')) -WindowStyle Hidden -PassThru
Write-Output ('Probe PID: '+$taskProbe.Id)
if(!$taskProbe.WaitForExit(55000)){$taskProbe.Kill();throw 'Native HTTP probe exceeded deadline'}
$taskProbe.Refresh()
if(Test-Path -LiteralPath (Join-Path $taskOut 'error.txt')){Get-Content -Raw -LiteralPath (Join-Path $taskOut 'error.txt')}
if(Test-Path -LiteralPath (Join-Path $taskOut 'network-progress.txt')){Get-Content -Raw -LiteralPath (Join-Path $taskOut 'network-progress.txt')}
if($taskProbe.ExitCode -ne 0){throw ('Native probe exited '+$taskProbe.ExitCode)}
Get-Content -Raw -LiteralPath (Join-Path $taskOut 'network-report.json')
