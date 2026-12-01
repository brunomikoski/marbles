$ErrorActionPreference = 'Continue'
$harness = 'C:\harness'
$out = Join-Path $harness 'out'
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out | Remove-Item -Force -ErrorAction SilentlyContinue
Start-Transcript (Join-Path $out 'harness.txt') -Force | Out-Null

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
}
"@
[Win]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms

$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$stuck = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3'
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds

function Get-Bar {
    $h = [Win]::FindWindow('Shell_TrayWnd', '')
    if ($h -eq [IntPtr]::Zero) { return $null }
    $r = New-Object Win+RECT
    [Win]::GetWindowRect($h, [ref]$r) | Out-Null
    return $r
}

function Wait-Taskbar {
    for ($i = 0; $i -lt 60; $i++) {
        if (Get-Bar) { Start-Sleep -Seconds 4; return }
        Start-Sleep -Milliseconds 500
    }
    "taskbar did not come back"
}

function Save-Screen([string]$name) {
    $bmp = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($screen.X, $screen.Y, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Set-Taskbar([int]$location, [int]$align, [int]$size, [bool]$autohide) {
    Set-ItemProperty $adv TaskbarLocation $location -Type DWord
    Set-ItemProperty $adv TaskbarAl $align -Type DWord
    Set-ItemProperty $adv TaskbarSize $size -Type DWord
    if (Test-Path $stuck) {
        $s = (Get-ItemProperty $stuck).Settings
        $s[12] = [byte]$location
        if ($autohide) { $s[8] = 3 } else { $s[8] = 2 }
        Set-ItemProperty $stuck Settings $s
    } else { "no StuckRects3 yet" }
    Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
    Wait-Taskbar
}

function Run-Case([string]$name, [int]$location, [int]$align, [int]$size, [bool]$autohide, [bool]$cycle) {
    "== $name location=$location align=$align size=$size autohide=$autohide"
    Set-Taskbar $location $align $size $autohide
    $bar = Get-Bar
    "bar {0},{1} -> {2},{3}" -f $bar.Left, $bar.Top, $bar.Right, $bar.Bottom
    Remove-Item C:\run\island-spike.log -ErrorAction SilentlyContinue
    $p = Start-Process C:\run\island-spike.exe -PassThru
    Start-Sleep -Seconds 4
    Save-Screen $name
    $island = [Win]::FindWindow('IslandSpike', 'Island')
    if ($cycle -and $island -ne [IntPtr]::Zero) {
        [Win]::PostMessage($island, 0x0202, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        Start-Sleep -Milliseconds 1500
        Save-Screen "$name-waiting"
    }
    if ($autohide) {
        [Win]::SetCursorPos([int]($screen.Width / 2), $screen.Height - 1) | Out-Null
        Start-Sleep -Milliseconds 2500
        Save-Screen "$name-revealed"
        [Win]::SetCursorPos([int]($screen.Width / 2), [int]($screen.Height / 2)) | Out-Null
        Start-Sleep -Milliseconds 2500
        Save-Screen "$name-hidden-again"
    }
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    Copy-Item C:\run\island-spike.log (Join-Path $out "$name.log") -ErrorAction SilentlyContinue
}

"build {0}, screen {1}x{2}, dpi {3}" -f [Environment]::OSVersion.Version, $screen.Width, $screen.Height, [Win]::GetDpiForSystem()
"transparency {0}" -f (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -ErrorAction SilentlyContinue).EnableTransparency
Wait-Taskbar
New-Item -ItemType Directory -Force C:\run | Out-Null
Copy-Item C:\spike\island-spike.exe C:\run\ -Force

Run-Case 'bottom-centre' 3 1 0 $false $true
Run-Case 'bottom-left' 3 0 0 $false $false
Run-Case 'top' 1 1 0 $false $true
Run-Case 'left' 0 1 0 $false $true
Run-Case 'right' 2 1 0 $false $true
Run-Case 'bottom-small' 3 1 1 $false $true
Run-Case 'bottom-autohide' 3 1 0 $true $false

Stop-Transcript | Out-Null
Set-Content (Join-Path $out 'done.txt') 'done'
shutdown /s /t 3
