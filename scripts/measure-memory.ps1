param([Parameter(Mandatory=$true)][string]$Exe, [Parameter(Mandatory=$true)][string]$Output, [string]$Config)
$ErrorActionPreference = 'Stop'
$taskRepo = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $taskRepo
$taskExe = (Resolve-Path -LiteralPath $Exe).Path
$taskOut = [IO.Path]::GetFullPath((Join-Path $taskRepo $Output))
New-Item -ItemType Directory -Path $taskOut -Force | Out-Null
if (!("DockMemoryProbe" -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class DockMemoryProbe {
    public delegate bool EnumWindow(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindow callback, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, UIntPtr wp, IntPtr lp);
    [DllImport("user32.dll")] static extern bool PostThreadMessage(uint thread, uint msg, UIntPtr wp, IntPtr lp);
    [DllImport("psapi.dll", SetLastError=true)] static extern bool QueryWorkingSet(IntPtr process, IntPtr buffer, int size);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint flags);
    public static IntPtr Find(int processId, int tag) {
        IntPtr result = IntPtr.Zero;
        EnumWindows((w,d) => {uint p; GetWindowThreadProcessId(w,out p); if(p==processId && GetWindowLongPtr(w,-21).ToInt64()==tag) {result=w; return false;} return true;},IntPtr.Zero);
        return result;
    }
    public static long PrivateWorkingSet(IntPtr process) {
        int size=4*1024*1024;
        IntPtr buffer=Marshal.AllocHGlobal(size);
        try {
            if(!QueryWorkingSet(process,buffer,size)) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            long count=Marshal.ReadIntPtr(buffer).ToInt64(), pages=0;
            if(count>(size/IntPtr.Size)-1) throw new Exception("Working-set buffer too small");
            for(int i=0;i<count;i++) if((Marshal.ReadIntPtr(buffer,(i+1)*IntPtr.Size).ToInt64() & 0x100)==0) pages++;
            return pages*Environment.SystemPageSize;
        } finally {Marshal.FreeHGlobal(buffer);}
    }
    public static void Quit(IntPtr window) { uint pid; uint t=GetWindowThreadProcessId(window,out pid); PostThreadMessage(t,0x12,UIntPtr.Zero,IntPtr.Zero); }
}
'@
}
if (!$Config) { $Config = Join-Path $env:APPDATA 'dock_box/config.json' }
if (!(Test-Path -LiteralPath $Config)) { throw 'Pass an existing config with -Config for a reproducible workload.' }
$taskSource = Get-Content -Raw -LiteralPath $Config
[IO.File]::WriteAllText((Join-Path $taskOut 'input-config.json'), $taskSource, [Text.UTF8Encoding]::new($false))
$taskMeasurements = @()
foreach ($taskMode in @('solid','builtin','random')) {
    $taskProfile = Join-Path $taskOut $taskMode
    New-Item -ItemType Directory -Path $taskProfile -Force | Out-Null
    $taskConfig = $taskSource | ConvertFrom-Json
    $taskOverrides = @{ backgroundMode=$taskMode; blockNetwork=$true; showTray=$false; launchOnStartup=$false; startupAnimation=$false; backgroundOpacity=100; backgroundBlur=0 }
    foreach ($taskKey in $taskOverrides.Keys) { $taskConfig.settings | Add-Member -MemberType NoteProperty -Name $taskKey -Value $taskOverrides[$taskKey] -Force }
    [IO.File]::WriteAllText((Join-Path $taskProfile 'config.json'), ($taskConfig | ConvertTo-Json -Depth 30), [Text.UTF8Encoding]::new($false))
    $taskCachedWallpaper = Join-Path (Split-Path -Parent $Config) 'wallpaper-cache.jpg'
    if (Test-Path -LiteralPath $taskCachedWallpaper) { Copy-Item -LiteralPath $taskCachedWallpaper -Destination (Join-Path $taskProfile 'wallpaper-cache.jpg') }
    $taskApp = Start-Process -FilePath $taskExe -ArgumentList @('--isolated','--profile',('"'+$taskProfile+'"')) -WorkingDirectory $taskRepo -WindowStyle Hidden -PassThru
    try {
        Start-Sleep -Seconds 2
        $taskPanel = [DockMemoryProbe]::Find($taskApp.Id,3)
        if ($taskPanel -eq [IntPtr]::Zero) { throw 'Control-center window was not created' }
        foreach ($taskStage in @('panel-open','panel-closed','panel-reopened','panel-reclosed')) {
            if ($taskStage -like '*closed') { [DockMemoryProbe]::PostMessage($taskPanel,0x10,[UIntPtr]::Zero,[IntPtr]::Zero) | Out-Null }
            elseif ($taskStage -eq 'panel-reopened') {
                $taskDock = [DockMemoryProbe]::Find($taskApp.Id,1)
                [DockMemoryProbe]::PostMessage($taskDock,0x8006,[UIntPtr]::Zero,[IntPtr]::Zero) | Out-Null
            }
            Start-Sleep -Milliseconds 1000
            if ($taskStage -eq 'panel-reopened') { $taskPanel = [DockMemoryProbe]::Find($taskApp.Id,3) }
            $taskApp.Refresh()
            if ($taskApp.HasExited) { throw 'Measured process exited unexpectedly' }
            $taskMeasurements += [pscustomobject]@{ mode=$taskMode; stage=$taskStage; workingSetBytes=$taskApp.WorkingSet64; privateWorkingSetBytes=[DockMemoryProbe]::PrivateWorkingSet($taskApp.Handle); privateCommitBytes=$taskApp.PrivateMemorySize64; gdiHandles=[DockMemoryProbe]::GetGuiResources($taskApp.Handle,0) }
        }
    } finally {
        if (!$taskApp.HasExited) {
            $taskDock = [DockMemoryProbe]::Find($taskApp.Id,1)
            if ($taskDock -ne [IntPtr]::Zero) { [DockMemoryProbe]::Quit($taskDock) }
            if (!$taskApp.WaitForExit(3000)) { $taskApp.Kill() }
        }
        $taskApp.Dispose()
    }
}
$taskResult = [ordered]@{ executable=$taskExe; sha256=(Get-FileHash -LiteralPath $taskExe -Algorithm SHA256).Hash; measuredAt=[DateTimeOffset]::Now.ToString('o'); configSha256=(Get-FileHash -LiteralPath $Config -Algorithm SHA256).Hash; input='same configuration; isolated process; networking blocked; cached random image or builtin fallback; no working-set trimming'; measurements=$taskMeasurements }
[IO.File]::WriteAllText((Join-Path $taskOut 'memory-report.json'), ($taskResult | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
$taskMeasurements | Format-Table
