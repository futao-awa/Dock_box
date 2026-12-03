param([switch]$SkipBuild, [string]$Validation = "See TESTING.md", [string]$SmokeReport, [string]$BenchmarkReport, [string]$BuildCommand = "scripts/rust.ps1 build --release --locked", [string]$Exe, [string]$TargetDir)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $taskRepo
if (!$SkipBuild) {
    if ($TargetDir) { & (Join-Path $PSScriptRoot 'rust.ps1') build --release --locked --target-dir $TargetDir }
    else { & (Join-Path $PSScriptRoot 'rust.ps1') build --release --locked }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
$taskVersion = (Select-String -LiteralPath (Join-Path $taskRepo 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$taskCommit = (& git rev-parse HEAD).Trim()
$taskDirty = !!(& git status --porcelain)
$taskTime = [DateTimeOffset]::Now
$taskBase = 'dock_box-' + $taskVersion + '-native-x64-local-' + $taskTime.ToString('yyyyMMdd-HHmmss') + '-g' + $taskCommit.Substring(0,7)
$taskBundle = Join-Path (Join-Path $taskRepo 'release') $taskBase
New-Item -ItemType Directory -Path $taskBundle -Force | Out-Null
$taskSourceZip = Join-Path $taskBundle ($taskBase + '-source.zip')
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$taskSourceStream = [IO.File]::Create($taskSourceZip)
$taskArchive = New-Object IO.Compression.ZipArchive($taskSourceStream, [IO.Compression.ZipArchiveMode]::Create)
try {
    $taskFiles = @(& git -c core.quotepath=false ls-files --cached --others --exclude-standard) | Sort-Object -Unique
    foreach ($taskRelative in $taskFiles) {
        $taskFile = [IO.Path]::GetFullPath((Join-Path $taskRepo $taskRelative))
        if (!$taskFile.StartsWith($taskRepo + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Source path escaped the repository.' }
        if (Test-Path -LiteralPath $taskFile -PathType Leaf) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskArchive, $taskFile, $taskRelative.Replace('\','/'), [IO.Compression.CompressionLevel]::Optimal) | Out-Null
        }
    }
} finally { $taskArchive.Dispose(); $taskSourceStream.Dispose() }
$taskExe = Join-Path $taskBundle ($taskBase + '.exe')
if (!$Exe) {
    if (!$TargetDir) { $TargetDir = Join-Path $taskRepo 'target' }
    $Exe = Join-Path $TargetDir 'release\dock_box.exe'
}
Copy-Item -LiteralPath $Exe -Destination $taskExe
$taskRustc = Join-Path $taskRepo '.cache\rust\rustup\toolchains\1.85.1-x86_64-pc-windows-msvc\bin\rustc.exe'
if (!(Test-Path -LiteralPath $taskRustc)) { $taskRustc = (Get-Command rustc -ErrorAction Stop).Source }
$taskCompiler = (& $taskRustc --version).Trim()
if ($SmokeReport) { Copy-Item -LiteralPath $SmokeReport -Destination (Join-Path $taskBundle 'smoke-report.json') }
if ($BenchmarkReport) { Copy-Item -LiteralPath $BenchmarkReport -Destination (Join-Path $taskBundle 'benchmark-report.json') }
$taskReadme = @"
dock_box $taskVersion - native Rust / Win32 x64
Run the .exe directly on Windows 10/11 x64. Exit previous versions first.
Configuration: %APPDATA%\dock_box\config.json
Ctrl+Shift+D or the dock context menu opens the control center.
The source ZIP preserves the local worktree, including uncommitted source.
"@
[IO.File]::WriteAllText((Join-Path $taskBundle 'START-HERE.txt'),$taskReadme,[Text.UTF8Encoding]::new($false))
$taskMetadata = [ordered]@{
    product='dock_box'; version=$taskVersion; channel='local'; variant='native-x64';
    runtime='Rust; Win32/GDI+ system DLLs; no Electron, WebView or .NET';
    host=[Environment]::OSVersion.VersionString; compiler=$taskCompiler; target='x86_64-pc-windows-msvc'; sourceCommit=$taskCommit; dirty=$taskDirty;
    builtAt=(Get-Item -LiteralPath $taskExe).LastWriteTimeUtc.ToString('o'); packagedAt=$taskTime.ToString('o'); buildCommand=$BuildCommand;
    executable=[IO.Path]::GetFileName($taskExe); sha256=(Get-FileHash -LiteralPath $taskExe -Algorithm SHA256).Hash;
    sourceSnapshot=[IO.Path]::GetFileName($taskSourceZip); sourceSha256=(Get-FileHash -LiteralPath $taskSourceZip -Algorithm SHA256).Hash;
    validation=$Validation
}
[IO.File]::WriteAllText((Join-Path $taskBundle 'build-info.json'),($taskMetadata | ConvertTo-Json -Depth 8),[Text.UTF8Encoding]::new($false))
Write-Output ('Executable: ' + $taskExe)
Write-Output ('Source snapshot: ' + $taskSourceZip)
Write-Output ('Build metadata: ' + (Join-Path $taskBundle 'build-info.json'))
