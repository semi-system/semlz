# click.ps1 PROGRAM : clicks on real notifications of the program and fails if its window stays behind.
param($program)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Desk {
    public struct Place { public int left, top, right, bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Place place);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window, int what, out int value, int size);
    [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int state);
}
"@
[void][Desk]::SetProcessDPIAware()
function Click($x, $y) {
    [void][Desk]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 150
    [Desk]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Desk]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
# Whether Windows shows one now. Its window is always there, but cloaked.
function Notification {
    $window = [Desk]::FindWindow("Windows.UI.Core.CoreWindow", "New notification"); $cloaked = 1
    if ($window -ne [IntPtr]::Zero) { [void][Desk]::DwmGetWindowAttribute($window, 14, [ref]$cloaked, 4) }
    if ($cloaked -eq 0) { $window }
}

# In the first hour of a new user Windows shows none.
Stop-Service w32time -ErrorAction SilentlyContinue; Set-Date (Get-Date).AddHours(3) | Out-Null
$failed = 0
try {
    Stop-Process -Name explorer -Force; Start-Sleep 5
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 4 }
    $state = 0; [void][Desk]::SHQueryUserNotificationState([ref]$state); "state of notifications: $state (5 shows them)"
    foreach ($before in "minimized", "hidden") {
        $ours = Start-Process -PassThru $program -ArgumentList $before; $null = $ours.Handle
        Start-Sleep 3
        $other = Start-Process -PassThru $program -ArgumentList "other"
        Start-Sleep 1; Click 200 200
        $until = (Get-Date).AddSeconds(8)
        while (-not ($window = Notification) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 200 }
        if ($window) {
            Start-Sleep -Milliseconds 900 # It slides in.
            $place = New-Object Desk+Place; [void][Desk]::GetWindowRect($window, [ref]$place)
            Click ([int](($place.left + $place.right) / 2)) ([int](($place.top + $place.bottom) / 2))
        }
        if (-not $ours.WaitForExit(20000)) { $ours.Kill() }
        $other.Kill()
        "${before}: $(@{ 0 = 'came to the front'; 1 = 'stayed behind'; 2 = 'nobody could click' }[$ours.ExitCode])"
        if ($ours.ExitCode -ne 0) { $failed = 1 }
    }
} finally { Set-Date (Get-Date).AddHours(-3) | Out-Null }
exit $failed
