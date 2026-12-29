<#
Measures a program from the outside, with what Windows tells about any process. Nothing of its files, traffic or windows is read.

outside.ps1 -Name Semlz -Program C:\…\Semlz.exe -Process Semlz -Out figures.json [-Rounds 5] [-Rest 300] [-Idle 60]

Each round starts the program, waits for its window, lets it rest, measures it with its window open, minimizes it and measures again. The
program must not run before, and is ended after each round.
#>
param([string]$Name, [string]$Program, [string[]]$Process, [string]$Out, [int]$Rounds = 5, [int]$Rest = 300, [int]$Idle = 60, [string[]]$Arguments = @())
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Seen {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr window, uint what, IntPtr a, IntPtr b, uint how, uint ms, out IntPtr answer);
}
"@
function All { @(Get-Process -Name $Process -ErrorAction SilentlyContinue) }
function Window { All | Where-Object { $_.MainWindowHandle -ne 0 -and [Seen]::IsWindowVisible($_.MainWindowHandle) } | Select-Object -First 1 }

# All processes of the program together: memory that only they pay for, that of the graphics card, and the share of one core.
function Measured([int]$seconds) {
    $before = @{}; foreach ($one in All) { $before[$one.Id] = $one.TotalProcessorTime.TotalSeconds }
    $clock = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep $seconds
    $now = All; $used = 0
    foreach ($one in $now) { $used += $one.TotalProcessorTime.TotalSeconds - $(if ($before.ContainsKey($one.Id)) { $before[$one.Id] } else { 0 }) }
    $cpu = 100 * $used / $clock.Elapsed.TotalSeconds
    $ids = $now.Id
    $resident = (Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } | Measure-Object WorkingSetPrivate -Sum).Sum
    $graphics = (Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^pid_(\d+)_' -and $ids -contains [int]$Matches[1] } | Measure-Object DedicatedUsage -Sum).Sum
    [ordered]@{
        processes = $now.Count
        private_mb = [math]::Round(($now | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 1)
        private_working_set_mb = [math]::Round($resident / 1MB, 1)
        graphics_mb = [math]::Round($graphics / 1MB, 1)
        cpu_percent_of_a_core = [math]::Round($cpu, 2)
    }
}

if (All) { throw "$Name runs already" }
$runs = foreach ($round in 1..$Rounds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [void](Start-Process $Program -ArgumentList $(if ($Arguments) { $Arguments } else { " " }) -PassThru)
    while (-not ($window = Window) -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 5 }
    if (-not $window) { throw "no window after a minute" }
    # Until it answers. What it shows by then differs from program to program.
    $answer = [IntPtr]::Zero
    [void][Seen]::SendMessageTimeout($window.MainWindowHandle, 0, [IntPtr]::Zero, [IntPtr]::Zero, 0, 30000, [ref]$answer)
    $started = [math]::Round($clock.Elapsed.TotalMilliseconds)
    Start-Sleep $Rest
    $window = Window
    $open = Measured $Idle
    [void][Seen]::ShowWindow($window.MainWindowHandle, 6); Start-Sleep 30
    $minimized = Measured $Idle
    [ordered]@{ window_ms = $started; open = $open; minimized = $minimized }
    Write-Host "$Name, round ${round}: window after $started ms, open $($open.private_mb) MB in $($open.processes) processes, minimized $($minimized.private_mb) MB, CPU $($open.cpu_percent_of_a_core) %"
    All | Stop-Process -Force; Start-Sleep 5
}
$file = Get-Item $Program
[ordered]@{ name = $Name; version = $file.VersionInfo.ProductVersion; date = (Get-Date -Format yyyy-MM-dd); rest_s = $Rest; idle_s = $Idle; runs = @($runs) } |
    ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $Out
