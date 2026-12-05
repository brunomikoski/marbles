$ErrorActionPreference = 'Continue'
$harness = 'C:\harness'
$out = Join-Path $harness 'out\shell'
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out | Remove-Item -Force -ErrorAction SilentlyContinue
Start-Transcript (Join-Path $out 'shell.txt') -Force | Out-Null

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    public static string Class(IntPtr h) { var s = new System.Text.StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
    public static bool Under(IntPtr window, IntPtr bar) {
        IntPtr current = window;
        for (int i = 0; i < 10000; i++) {
            current = GetWindow(current, 3);
            if (current == IntPtr.Zero) return false;
            if (current == bar) return true;
        }
        return false;
    }
}
"@
[Win]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms

$port = '47830'
$run = 'C:\run'
$cli = Join-Path $run 'marbles-cli.exe'
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$env:SMART_DOCK_PORT = $port
$env:APPDATA = Join-Path $run 'appdata'
$results = @()
$lost = 0

function Get-Bar {
    $h = [Win]::FindWindow('Shell_TrayWnd', [NullString]::Value)
    if ($h -eq [IntPtr]::Zero) { return $null }
    $r = New-Object Win+RECT
    [Win]::GetWindowRect($h, [ref]$r) | Out-Null
    return @{ Hwnd = $h; Rect = $r }
}

function Wait-Taskbar {
    for ($i = 0; $i -lt 60; $i++) {
        if (Get-Bar) { Start-Sleep -Seconds 4; return }
        Start-Sleep -Milliseconds 500
    }
    "taskbar did not come back"
}

function Save-Screen([string]$name) {
    $top = [Math]::Max(0, $screen.Height - 400)
    $bmp = New-Object System.Drawing.Bitmap $screen.Width, ($screen.Height - $top)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($screen.X, $top, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Find-Stage([int]$owner, $on) {
    $after = [IntPtr]::Zero
    while ($true) {
        $h = [Win]::FindWindowEx([IntPtr]::Zero, $after, 'IslandSpikeStage', [NullString]::Value)
        if ($h -eq [IntPtr]::Zero) { return [IntPtr]::Zero }
        $after = $h
        $p = 0
        [Win]::GetWindowThreadProcessId($h, [ref]$p) | Out-Null
        $r = New-Object Win+RECT
        [Win]::GetWindowRect($h, [ref]$r) | Out-Null
        $meets = $r.Left -lt $on.Right -and $on.Left -lt $r.Right -and $r.Top -lt $on.Bottom -and $on.Top -lt $r.Bottom
        if ($p -eq $owner -and $meets -and [Win]::IsWindowVisible($h)) { return $h }
    }
}

function Test-Drawn($rect) {
    $width = $rect[2] - $rect[0]
    $height = $rect[3] - $rect[1]
    $bmp = New-Object System.Drawing.Bitmap $width, $height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect[0], $rect[1], 0, 0, $bmp.Size)
    $g.Dispose()
    $corner = $bmp.GetPixel(0, [int]($height / 2)).GetBrightness()
    $marked = 0
    for ($x = 0; $x -lt $width; $x += 2) {
        for ($y = 0; $y -lt $height; $y += 2) {
            if ([Math]::Abs($bmp.GetPixel($x, $y).GetBrightness() - $corner) -gt 0.25) { $marked++ }
        }
    }
    $bmp.Dispose()
    return $marked -gt 20
}

function Get-State {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $text = & $cli state 2>$null
    $watch.Stop()
    if ($LASTEXITCODE -ne 0) { return $null }
    $state = ($text -join "`n") | ConvertFrom-Json
    $state | Add-Member -NotePropertyName answered_ms -NotePropertyValue $watch.ElapsedMilliseconds
    return $state
}

function Test-Dock([string]$name, [int]$seconds = 10, [switch]$Covered) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $why = 'not checked'
    $slowest = 0
    while ($watch.Elapsed.TotalSeconds -lt $seconds) {
        $state = Get-State
        $bar = Get-Bar
        $why = ''
        if (-not $state) { $why = 'the dock did not answer' }
        elseif (-not $bar) { $why = 'no taskbar' }
        else {
            $slowest = [Math]::Max($slowest, $state.answered_ms)
            $island = $state.islands | Where-Object { $_.rect } | Select-Object -First 1
            $stage = Find-Stage $dock.Id $bar.Rect
            if (-not $island) { $why = 'no island has a place on the taskbar' }
            elseif ($island.rect[0] -lt $bar.Rect.Left -or $island.rect[2] -gt $bar.Rect.Right -or $island.rect[1] -lt $bar.Rect.Top -or $island.rect[3] -gt $bar.Rect.Bottom) { $why = "the island $($island.rect -join ',') is off the taskbar" }
            elseif ($stage -eq [IntPtr]::Zero) { $why = 'no visible window draws the island on the taskbar' }
            elseif ([Win]::Under($stage, $bar.Hwnd)) { $why = 'the island is under the taskbar' }
            elseif ($state.resting -and $state.resting -ne 'economy') { $why = "the dock rests: $($state.resting)" }
            elseif ($Covered -and (Test-Drawn $island.rect)) { $why = 'the island shows over Start' }
            elseif (-not $Covered -and -not (Test-Drawn $island.rect)) { $why = 'the island is not on the screen: something covers it' }
        }
        if ($why -eq '') { break }
        Start-Sleep -Milliseconds 100
    }
    $front = [Win]::Class([Win]::GetForegroundWindow())
    $lost = @(Get-Content (Join-Path $run "marbles.$port.log") -ErrorAction SilentlyContinue | Select-String 'Invalid window handle').Count
    if ($why -eq '' -and $lost -gt $script:lost) { $why = "the dock followed a taskbar that is gone ($($lost - $script:lost) times)" }
    $script:lost = $lost
    $verdict = 'PASS'
    if ($why -ne '') { $verdict = 'FAIL' }
    $line = "{0} {1} after {2:N1} s (state answered in {3} ms at most, front {4}) {5}" -f $verdict, $name, $watch.Elapsed.TotalSeconds, $slowest, $front, $why
    $line
    $script:results += $line
    Save-Screen $name
    & $cli shot (Join-Path $out "$name-shot.png") | Out-Null
}

function Press([byte[]]$keys) {
    foreach ($k in $keys) { [Win]::keybd_event($k, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30 }
    [array]::Reverse($keys)
    foreach ($k in $keys) { [Win]::keybd_event($k, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30 }
}

function Restart-Explorer([string]$name) {
    $old = [Win]::FindWindow('Shell_TrayWnd', [NullString]::Value)
    $was = (Get-Bar).Rect
    Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $hidden = $null
    while ($true) {
        $h = [Win]::FindWindow('Shell_TrayWnd', [NullString]::Value)
        if ($h -ne [IntPtr]::Zero -and $h -ne $old) { break }
        if ($null -eq $hidden -and (Find-Stage $dock.Id $was) -eq [IntPtr]::Zero) {
            $hidden = $watch.Elapsed.TotalSeconds
            Save-Screen "$name-gap"
        }
        if ($watch.Elapsed.TotalSeconds -gt 10 -and -not (Get-Process explorer -ErrorAction SilentlyContinue)) { "  Windows did not restart Explorer: starting it"; Start-Process explorer }
        if ($watch.Elapsed.TotalSeconds -gt 30) { "  no new taskbar within 30 s"; break }
        Start-Sleep -Milliseconds 20
    }
    "  new taskbar window {0} {1:N1} s after Explorer was killed" -f $h, $watch.Elapsed.TotalSeconds
    $line = "FAIL $name-gap: the marbles stayed on the screen with no taskbar under them"
    if ($null -ne $hidden) { $line = "PASS {0}-gap: the marbles went {1:N2} s after Explorer was killed, {2:N1} s before the new taskbar" -f $name, $hidden, ($watch.Elapsed.TotalSeconds - $hidden) }
    $line
    $script:results += $line
    $script:lost = [int]::MaxValue
    Test-Dock $name
    Start-Sleep -Seconds 8
    Test-Dock "$name-settled"
}

"build {0}, screen {1}x{2}, remote session {3}, session {4}" -f [Environment]::OSVersion.Version, $screen.Width, $screen.Height, [Win]::GetSystemMetrics(0x1000), $env:SESSIONNAME
Wait-Taskbar
New-Item -ItemType Directory -Force $run, $env:APPDATA | Out-Null
Copy-Item C:\spike\Marbles.exe, C:\spike\marbles-cli.exe $run -Force
Set-Content (Join-Path $run "marbles.$port.settings.json") '{"dock":{"lanes":[["clocks"]],"offered":["feedback"],"auto_detect":false}}'
$dock = Start-Process (Join-Path $run 'Marbles.exe') -PassThru
Test-Dock 'started' 20

Restart-Explorer 'explorer-restarted'
Restart-Explorer 'explorer-restarted-again'
Restart-Explorer 'explorer-restarted-third'

$window = Start-Process cmd -ArgumentList '/k title Win+D' -PassThru
Start-Sleep -Seconds 2
Press @(0x5B, 0x44)
Start-Sleep -Milliseconds 1500
Test-Dock 'show-desktop'
Press @(0x5B, 0x44)
Start-Sleep -Milliseconds 1500
Test-Dock 'desktop-restored'
Stop-Process -Id $window.Id -Force -ErrorAction SilentlyContinue

Press @(0x5B)
Start-Sleep -Milliseconds 1500
Test-Dock 'start-open' -Covered
Press @(0x1B)
Start-Sleep -Milliseconds 1500
Test-Dock 'start-closed'

"dock still running: {0}" -f (-not $dock.HasExited)
"== results"
$results
& $cli quit | Out-Null
Start-Sleep -Seconds 2
Copy-Item (Join-Path $run "marbles.$port.log") (Join-Path $out 'marbles.log') -ErrorAction SilentlyContinue
Stop-Transcript | Out-Null
Set-Content (Join-Path $out 'done.txt') 'done'
shutdown /s /t 3
