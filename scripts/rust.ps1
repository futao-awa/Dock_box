param([Parameter(ValueFromRemainingArguments=$true)][string[]]$CargoArgs)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $taskRepo
$taskCache = Join-Path $taskRepo '.cache\rust'
if (Test-Path -LiteralPath (Join-Path $taskCache 'cargo\bin\cargo.exe')) {
    $env:CARGO_HOME = Join-Path $taskCache 'cargo'
    $env:RUSTUP_HOME = Join-Path $taskCache 'rustup'
    $taskCargo = Join-Path $env:CARGO_HOME 'bin\cargo.exe'
} else { $taskCargo = (Get-Command cargo -ErrorAction Stop).Source }
$taskProgramFilesX86 = [Environment]::GetFolderPath('ProgramFilesX86')
$taskVswhere = Join-Path $taskProgramFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path -LiteralPath $taskVswhere) {
    $taskVs = & $taskVswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($taskVs) {
        $taskVc = Get-ChildItem -LiteralPath (Join-Path $taskVs 'VC\Tools\MSVC') -Directory | Sort-Object Name -Descending | Select-Object -First 1
        if ($taskVc) {
            $env:PATH = (Join-Path $taskVc.FullName 'bin\Hostx64\x64') + ';' + $env:PATH
            $env:LIB = (Join-Path $taskVc.FullName 'lib\x64') + ';' + $env:LIB
        }
    }
}
$taskSdk = Join-Path $taskProgramFilesX86 'Windows Kits\10'
$taskSdkVersion = Get-ChildItem -LiteralPath (Join-Path $taskSdk 'Lib') -Directory | Sort-Object Name -Descending | Select-Object -First 1
if ($taskSdkVersion) {
    $env:PATH = (Join-Path $taskSdk "bin\$($taskSdkVersion.Name)\x64") + ';' + $env:PATH
    $env:LIB = (Join-Path $taskSdkVersion.FullName 'um\x64') + ';' + (Join-Path $taskSdkVersion.FullName 'ucrt\x64') + ';' + $env:LIB
}
if (!$CargoArgs) { $CargoArgs = @('build','--release','--locked') }
& $taskCargo @CargoArgs
exit $LASTEXITCODE
