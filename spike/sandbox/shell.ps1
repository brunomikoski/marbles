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
    [StructLayout(LayoutKind.Sequential)] public struct GUITHREADINFO { public int cbSize, flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public RECT rcCaret; }
    [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint thread, ref GUITHREADINFO info);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
    [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
    public static IntPtr Focus(IntPtr window) {
        uint pid;
        uint thread = GetWindowThreadProcessId(window, out pid);
        var info = new GUITHREADINFO(); info.cbSize = Marshal.SizeOf(info);
        GetGUIThreadInfo(thread, ref info);
        return info.hwndFocus;
    }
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

function Test-Dock([string]$name, [int]$seconds = 10) {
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
            elseif (-not (Test-Drawn $island.rect)) { $why = 'the island is not on the screen: something covers it' }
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

function Click([int]$x, [int]$y, [switch]$Right) {
    [Win]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 200
    $down = 0x2
    $up = 0x4
    if ($Right) { $down = 0x8; $up = 0x10 }
    [Win]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Win]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero)
}

function Wait-For([scriptblock]$test, [int]$seconds = 3) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $seconds) {
        $state = Get-State
        if ($state -and (& $test $state)) { return $watch.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 50
    }
    return $null
}

function Test-Input([string]$name) {
    $island = (Get-State).islands | Where-Object { $_.rect } | Select-Object -First 1
    $x = [int](($island.rect[0] + $island.rect[2]) / 2)
    $y = [int](($island.rect[1] + $island.rect[3]) / 2)
    $front = [Win]::GetForegroundWindow()
    Click $x $y
    $opened = Wait-For { param($s) $s.card.open }
    $kept = [Win]::GetForegroundWindow() -eq $front
    & $cli card close | Out-Null
    Start-Sleep -Milliseconds 500
    Click $x $y -Right
    $menu = Wait-For { param($s) $s.menu.open }
    $before = (Get-State).menu.panels[0].hot
    Press @(0x28)
    $moved = Wait-For { param($s) $s.menu.panels[0].hot -ne $before }
    Press @(0x1B)
    $closed = Wait-For { param($s) -not $s.menu.open }
    $why = @()
    if ($null -eq $opened) { $why += 'a click did not open the card' }
    if (-not $kept) { $why += 'the click took focus from the app in front' }
    if ($null -eq $menu) { $why += 'a right-click did not open the menu' }
    if ($null -eq $moved) { $why += 'the Down key did not reach the menu' }
    if ($null -eq $closed) { $why += 'Escape did not close the menu' }
    $verdict = 'PASS'
    if ($why.Count -gt 0) { $verdict = 'FAIL' }
    $line = "{0} {1}: card {2} s, menu {3} s, Down {4} s, Escape {5} s {6}" -f $verdict, $name, $opened, $menu, $moved, $closed, ($why -join '; ')
    $line
    $script:results += $line
}

function Ask-Dock([int]$ms = 1500) {
    $file = Join-Path $run 'ask.json'
    Remove-Item $file -ErrorAction SilentlyContinue
    $p = Start-Process $cli -ArgumentList 'state' -NoNewWindow -PassThru -RedirectStandardOutput $file
    if (-not $p.WaitForExit($ms)) {
        $p.Kill()
        return $null
    }
    return (Get-Content $file -Raw | ConvertFrom-Json)
}

function Wait-Card([int]$seconds) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $seconds) {
        $state = Ask-Dock
        if ($state -and $state.card.open) { return '{0:N1} s' -f $watch.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 100
    }
    return 'never'
}

function Test-Frozen([string]$name) {
    $explorer = Get-Process explorer | Select-Object -First 1
    $island = (Get-State).islands | Where-Object { $_.rect } | Select-Object -First 1
    $x = [int](($island.rect[0] + $island.rect[2]) / 2)
    $y = [int](($island.rect[1] + $island.rect[3]) / 2)
    [Win]::NtSuspendProcess($explorer.Handle) | Out-Null
    try {
        Start-Sleep -Milliseconds 500
        $answered = $null -ne (Ask-Dock)
        Click $x $y
        $opened = Wait-Card 3
    }
    finally {
        [Win]::NtResumeProcess($explorer.Handle) | Out-Null
    }
    $late = Wait-Card 5
    $back = $null -ne (Ask-Dock 3000)
    & $cli card close | Out-Null
    $line = "     {0}: with Explorer frozen the dock answered: {1}, a click opened the card: {2}; once Explorer went on, the card: {3}, the dock answers: {4}" -f $name, $answered, $opened, $late, $back
    $line
    $script:results += $line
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

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$ae = [Windows.Automation.AutomationElement]
$tree = [Windows.Automation.TreeScope]

function Get-Pref([string]$value) { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name $value -ErrorAction SilentlyContinue).$value }

function Get-Thickness {
    $b = Get-Bar
    if (-not $b) { return 0 }
    return $b.Rect.Bottom - $b.Rect.Top
}

function Wait-Thickness([int]$from, [int]$seconds = 6) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $seconds) {
        if ((Get-Thickness) -ne $from) { return '{0:N2} s' -f $watch.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 50
    }
    return 'no change'
}

function Get-Free {
    $state = Get-State
    if (-not $state) { return 'no dock' }
    return (@($state.bars[0].free) | ForEach-Object { '[' + ($_ -join ',') + ']' }) -join ' '
}

function Get-Capsule([int]$thick, [double]$scale) {
    $full = [Math]::Round(32 * $scale, [MidpointRounding]::AwayFromZero)
    return [Math]::Min($full, $thick - [Math]::Round(8 * $scale, [MidpointRounding]::AwayFromZero))
}

function Get-Marks($rect) {
    $width = $rect[2] - $rect[0]
    $height = $rect[3] - $rect[1]
    $bmp = New-Object System.Drawing.Bitmap $width, $height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect[0], $rect[1], 0, 0, $bmp.Size)
    $g.Dispose()
    $values = New-Object System.Collections.Generic.List[double]
    for ($x = [int]($width * 0.15); $x -lt [int]($width * 0.85); $x += 2) {
        for ($y = [int]($height * 0.3); $y -lt [int]($height * 0.7); $y += 2) { $values.Add($bmp.GetPixel($x, $y).GetBrightness()) }
    }
    $bmp.Dispose()
    $sorted = @($values | Sort-Object)
    $median = $sorted[[int]($sorted.Count / 2)]
    return @($values | Where-Object { [Math]::Abs($_ - $median) -gt 0.3 }).Count
}

function Test-Fit([string]$name) {
    $state = Get-State
    $bar = Get-Bar
    $why = @()
    $seen = @()
    if (-not $state -or -not $bar) { $why += 'no dock or no taskbar' }
    else {
        $thick = $bar.Rect.Bottom - $bar.Rect.Top
        $want = Get-Capsule $thick $state.bars[0].scale
        $built = @(Get-Content (Join-Path $run "marbles.$port.log") -ErrorAction SilentlyContinue | Select-String 'capsule=(\d+) px' | ForEach-Object { [int]$_.Matches[0].Groups[1].Value })
        $capsule = $script:capsule
        if ($built.Count -gt 0) { $capsule = $built[-1] }
        if ($capsule -ne $want) { $why += "the marbles are $capsule px for a $thick px taskbar, not $want px" }
        foreach ($island in @($state.islands | Where-Object { $_.rect })) {
            $ids = $island.ids -join '+'
            if ($island.rect[1] -ne $bar.Rect.Top -or $island.rect[3] -ne $bar.Rect.Bottom) { $why += "$ids spans $($island.rect[1])..$($island.rect[3]), the taskbar $($bar.Rect.Top)..$($bar.Rect.Bottom)" }
            $marks = Get-Marks $island.rect
            $seen += "$ids $marks"
            if ($marks -lt 8) { $why += "$ids is drawn empty" }
        }
    }
    $verdict = 'PASS'
    if ($why.Count -gt 0) { $verdict = 'FAIL' }
    $line = "{0} {1}-fit: taskbar {2} px, marbles {3} px, marks inside: {4} {5}" -f $verdict, $name, $thick, $capsule, ($seen -join ', '), ($why -join '; ')
    $line
    $script:results += $line
}

function Get-Combo($settings, [string]$label) {
    $condition = New-Object Windows.Automation.PropertyCondition($ae::ControlTypeProperty, [Windows.Automation.ControlType]::ComboBox)
    return @($settings.FindAll($tree::Descendants, $condition)) | Where-Object { $_.Current.Name -like "*$label*" } | Select-Object -First 1
}

function Open-TaskbarSettings {
    Start-Process 'ms-settings:taskbar'
    $condition = New-Object Windows.Automation.PropertyCondition($ae::NameProperty, 'Settings')
    for ($i = 0; $i -lt 120; $i++) {
        $window = $ae::RootElement.FindFirst($tree::Children, $condition)
        if ($window -and (Get-Combo $window 'smaller')) { return $window }
        Start-Sleep -Milliseconds 500
    }
    Write-Host '  Settings never showed the smaller-icons setting'
    return $null
}

function Get-Items($settings, $combo) {
    $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Start-Sleep -Milliseconds 700
    $kind = New-Object Windows.Automation.PropertyCondition($ae::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
    $items = @($combo.FindAll($tree::Descendants, $kind))
    if ($items.Count -eq 0) { $items = @($settings.FindAll($tree::Descendants, $kind)) }
    return $items
}

function Close-Combo($combo) {
    try { $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}
    Start-Sleep -Milliseconds 300
}

function Get-Options($settings, [string]$label) {
    $combo = Get-Combo $settings $label
    if (-not $combo) { return @() }
    $names = @(Get-Items $settings $combo | ForEach-Object { $_.Current.Name })
    Close-Combo $combo
    return $names
}

function Select-Option($settings, [string]$label, [string]$option) {
    $combo = Get-Combo $settings $label
    if (-not $combo) { return $false }
    $item = Get-Items $settings $combo | Where-Object { $_.Current.Name -eq $option } | Select-Object -First 1
    if ($item) { $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select() }
    Close-Combo $combo
    return $null -ne $item
}

function Set-Option($settings, [string]$label, [string]$option) {
    $from = Get-Thickness
    if (-not (Select-Option $settings $label $option)) { "  no '$option' in '$label'"; return }
    $moved = Wait-Thickness $from
    Start-Sleep -Seconds 2
    $name = (($label + '-' + $option) -replace '[^A-Za-z-]', '').ToLower()
    "  {0}: '{1}', IconSizePreference={2}, TaskbarSize={3}, taskbar {4} -> {5} px ({6}), free {7}" -f $label, $option, (Get-Pref 'IconSizePreference'), (Get-Pref 'TaskbarSize'), $from, (Get-Thickness), $moved, (Get-Free)
    Test-Dock $name
    Test-Fit $name
}

function Fill-Taskbar([string]$name) {
    $windows = @(1..40 | ForEach-Object { Start-Process cmd -ArgumentList "/k title Window $_" -PassThru; Start-Sleep -Milliseconds 300 })
    Start-Sleep -Seconds 3
    "  {0}: {1} windows open, taskbar {2} px, free {3}" -f $name, $windows.Count, (Get-Thickness), (Get-Free)
    Test-Dock $name
    Test-Fit $name
    $windows | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 3
    "  {0}-emptied: taskbar {1} px, free {2}" -f $name, (Get-Thickness), (Get-Free)
    Test-Dock "$name-emptied"
    Test-Fit "$name-emptied"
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
Test-Dock 'start-open'
Press @(0x1B)
Start-Sleep -Milliseconds 1500
Test-Dock 'start-closed'

Test-Input 'clicks-and-keys'
Test-Frozen 'explorer-frozen'

Press @(0x5B, 0x54)
Start-Sleep -Milliseconds 800
$bar = Get-Bar
$taskbarFocus = [Win]::Focus($bar.Hwnd)
$dockFocus = [Win]::Focus((Find-Stage $dock.Id $bar.Rect))
"input shared with the taskbar: {0} (taskbar thread focus {1}, dock thread sees {2})" -f ($taskbarFocus -ne [IntPtr]::Zero -and $dockFocus -eq $taskbarFocus), $taskbarFocus, $dockFocus
Press @(0x1B)

$script:capsule = Get-Capsule (Get-Thickness) (Get-State).bars[0].scale
$settings = Open-TaskbarSettings
if ($settings) {
    $labels = @((Get-Combo $settings 'smaller').Current.Name, 'Taskbar size')
    foreach ($label in $labels) {
        $options = @(Get-Options $settings $label)
        "  '{0}' offers: {1}" -f $label, ($options -join ' | ')
        if ($options.Count -eq 0) { continue }
        foreach ($option in ($options + $options[0])) { Set-Option $settings $label $option }
    }
    $full = @(Get-Options $settings $labels[0]) | Where-Object { $_ -like '*full*' } | Select-Object -First 1
    if ($full -and (Select-Option $settings 'Combine taskbar buttons and hide labels' 'Never')) {
        Set-Option $settings $labels[0] $full
        Fill-Taskbar 'icons-filled'
    }
}

"dock still running: {0}" -f (-not $dock.HasExited)
"== results"
$results
& $cli quit | Out-Null
Start-Sleep -Seconds 2
Copy-Item (Join-Path $run "marbles.$port.log") (Join-Path $out 'marbles.log') -ErrorAction SilentlyContinue
Stop-Transcript | Out-Null
Set-Content (Join-Path $out 'done.txt') 'done'
shutdown /s /t 3
