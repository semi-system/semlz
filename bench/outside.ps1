<#
Measures a program from the outside, with what Windows tells about any process. Nothing of its files, traffic or windows is read.

outside.ps1 -Name Semlz -Program C:\…\Semlz.exe -Process Semlz -Out figures.json [-Rounds 5] [-Rest 300] [-Idle 60]

Each round starts the program, waits for its window, gives it the same size as any other, lets it rest, measures it with its window open, minimizes it and measures again. The
program must not run before, and is ended after each round: with the argument -Quit, or else by force, which can leave its icon beside
the clock until the mouse is over it. A round in which somebody closes the window is done again.
#>
param([string]$Name, [string]$Program, [string[]]$Process, [string]$Out, [int]$Rounds = 5, [int]$Rest = 300, [int]$Idle = 60, [int]$Width = 1100, [int]$Height = 740, [string[]]$Arguments = @(), [string]$Quit = "", [string]$Version = "", [string]$Folder = "")
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Seen {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window, int x, int y, int width, int height, bool draw);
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

function End {
    if ($Quit) { Start-Process $Program -ArgumentList $Quit -Wait; Start-Sleep 3 }
    All | Stop-Process -Force; Start-Sleep 5
}

if (All) { throw "$Name runs already" }
$runs = for ($round = 1; $round -le $Rounds; $round++) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [void](Start-Process $Program -ArgumentList $(if ($Arguments) { $Arguments } else { " " }) -PassThru)
    while (-not ($window = Window) -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 5 }
    if (-not $window) { throw "no window after a minute" }
    # Until it answers. What it shows by then differs from program to program.
    $answer = [IntPtr]::Zero
    [void][Seen]::SendMessageTimeout($window.MainWindowHandle, 0, [IntPtr]::Zero, [IntPtr]::Zero, 0, 30000, [ref]$answer)
    $started = [math]::Round($clock.Elapsed.TotalMilliseconds)
    [void][Seen]::ShowWindow($window.MainWindowHandle, 9); [void][Seen]::MoveWindow($window.MainWindowHandle, 200, 150, $Width, $Height, $true)
    Start-Sleep $Rest
    $window = Window
    if (-not $window) { Write-Host "$Name, round ${round}: its window is gone, once more"; End; $round--; continue }
    $open = Measured $Idle
    [void][Seen]::ShowWindow($window.MainWindowHandle, 6); Start-Sleep 30
    $minimized = Measured $Idle
    [ordered]@{ window_ms = $started; open = $open; minimized = $minimized }
    Write-Host "$Name, round ${round}: window after $started ms, open $($open.private_mb) MB in $($open.processes) processes, minimized $($minimized.private_mb) MB, CPU $($open.cpu_percent_of_a_core) %"
    End
}
# -Version if the program that is started does not know it, -Folder for the size of what is installed.
if (-not $Version) { $Version = (Get-Item $Program).VersionInfo.ProductVersion }
$installed = if ($Folder) { [math]::Round((Get-ChildItem $Folder -Recurse -File | Measure-Object Length -Sum).Sum / 1MB) }
[ordered]@{ name = $Name; version = $Version; installed_mb = $installed; date = (Get-Date -Format yyyy-MM-dd); rest_s = $Rest; idle_s = $Idle; runs = @($runs) } |
    ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $Out
