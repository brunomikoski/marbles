$ErrorActionPreference = 'Continue'
$harness = 'C:\harness'
$out = Join-Path $harness 'out\install'
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out | Remove-Item -Force -ErrorAction SilentlyContinue
Start-Transcript (Join-Path $out 'install.txt') -Force | Out-Null

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
}
"@
[Win]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$utf8 = New-Object System.Text.UTF8Encoding $false
$results = New-Object System.Collections.Generic.List[string]

# The installed dock signs in unless SMART_DOCK_PORT is set, and then offers Claude Code only through CLAUDE_CONFIG_DIR; both are set to the defaults so every path is a real install's.
$env:SMART_DOCK_PORT = '47821'
$env:SMART_DOCK_DESKTOP = '1'

function Save-Screen([string]$name, [int]$height = 400) {
    $top = [Math]::Max(0, $screen.Height - $height)
    $bmp = New-Object System.Drawing.Bitmap $screen.Width, ($screen.Height - $top)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($screen.X, $top, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Get-Canon($value) {
    if ($null -eq $value) { return 'null' }
    if ($value -is [System.Management.Automation.PSCustomObject]) {
        $parts = foreach ($p in ($value.PSObject.Properties | Sort-Object Name)) { '"' + $p.Name + '":' + (Get-Canon $p.Value) }
        return '{' + ($parts -join ',') + '}'
    }
    if ($value -is [System.Array]) {
        $items = foreach ($item in $value) { Get-Canon $item }
        return '[' + ($items -join ',') + ']'
    }
    return (ConvertTo-Json $value -Compress)
}

function Read-Canon([string]$path) {
    if (-not (Test-Path $path)) { return '<missing>' }
    Get-Canon (Get-Content $path -Raw | ConvertFrom-Json)
}

function Check([string]$name, [bool]$ok, [string]$detail = '') {
    $line = '{0}  {1}' -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name
    if ($detail) { $line += "  ($detail)" }
    $results.Add($line)
    $line
}

function Invoke-Marbles([string]$save) {
    $text = (& $script:cli @args 2>&1 | Out-String).Trim()
    "> marbles-cli $($args -join ' ')  exit $LASTEXITCODE"
    if ($save) { [IO.File]::WriteAllText((Join-Path $out "$save.json"), $text, $utf8) }
    $script:last = $text
}

$claude = Join-Path $env:USERPROFILE '.claude'
$claudeSettings = Join-Path $claude 'settings.json'
$store = Join-Path $env:LOCALAPPDATA 'Packages\Claude_pzs8sxrjxfjjc\LocalCache\Roaming\Claude'
$desktopConfig = Join-Path $store 'claude_desktop_config.json'
New-Item -ItemType Directory -Force $claude, $store | Out-Null
$env:CLAUDE_CONFIG_DIR = $claude
$theirClaude = '{ "model": "opus", "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "echo mine" } ] } ] }, "statusLine": { "type": "command", "command": "echo my-line" } }'
$theirDesktop = '{ "mcpServers": { "files": { "command": "npx", "args": ["-y", "fs"] } }, "preferences": { "sidebarMode": "chat" } }'
[IO.File]::WriteAllText($claudeSettings, $theirClaude, $utf8)
[IO.File]::WriteAllText($desktopConfig, $theirDesktop, $utf8)
$claudeBefore = Read-Canon $claudeSettings
$desktopBefore = Read-Canon $desktopConfig
Check 'no downloaded Claude Desktop folder, only the Store one' (-not (Test-Path (Join-Path $env:APPDATA 'Claude')))

"== install"
$watch = [Diagnostics.Stopwatch]::StartNew()
$setup = Start-Process 'C:\install\Marbles-win-Setup.exe' -ArgumentList '--silent' -PassThru
$setup.WaitForExit(180000) | Out-Null
Check 'Setup.exe finished' $setup.HasExited ("exit {0}, {1:n1} s" -f $setup.ExitCode, $watch.Elapsed.TotalSeconds)
$root = Join-Path $env:LOCALAPPDATA 'Marbles'
$current = Join-Path $root 'current'
$cli = Join-Path $current 'marbles-cli.exe'
Check 'installed into %LOCALAPPDATA%\Marbles\current' (Test-Path $cli)
Get-ChildItem $root -Recurse -Depth 1 | Select-Object FullName | Format-Table -AutoSize | Out-String -Width 300

function Test-Dock {
    $client = New-Object Net.Sockets.TcpClient
    try { $client.Connect('127.0.0.1', 47821); return $true } catch { return $false } finally { $client.Close() }
}

Start-Sleep -Seconds 5
if (-not (Get-Process Marbles -ErrorAction SilentlyContinue)) {
    "Setup --silent started no dock; starting it as the Start menu shortcut does"
    Start-Process (Join-Path $root 'Marbles.exe')
}
$watch.Restart()
$up = $false
while ($watch.Elapsed.TotalSeconds -lt 60) {
    if (Test-Dock) { $up = $true; break }
    Start-Sleep -Milliseconds 250
}
Check 'the installed dock answers' $up ("{0:n1} s after it started" -f $watch.Elapsed.TotalSeconds)
$dock = Get-Process Marbles -ErrorAction SilentlyContinue | Select-Object -First 1
Check 'the dock runs from the install folder' ($dock -and $dock.Path -like "$current*") "$($dock.Path)"
Start-Sleep -Seconds 3
Save-Screen 'installed'
Get-ChildItem (Join-Path $root 'data') -Filter 'marbles.*log' | Copy-Item -Destination $out

"== connect"
Invoke-Marbles '' pick show:claude
Start-Sleep -Seconds 2
Invoke-Marbles 'card-offer' card open claude
$offer = $last | ConvertFrom-Json
$rows = @($offer.sections | ForEach-Object { $_.rows } | Where-Object { $_ })
Check 'the Claude card offers to connect Claude Code and Claude Desktop from the Store' (($rows -contains 'claude|connect') -and ($rows -contains 'claude|connect-chat')) ($rows -join ', ')
Invoke-Marbles '' shot (Join-Path $out 'card-offer.png')
Invoke-Marbles 'press-code' press 'claude|connect' 0
$pressed = $last | ConvertFrom-Json
$rows = @($pressed.sections | ForEach-Object { $_.rows } | Where-Object { $_ })
Check 'Connect Claude Code takes its offer off the card' ($rows -notcontains 'claude|connect') ($rows -join ', ')
Invoke-Marbles '' card close
Start-Sleep -Seconds 1
Invoke-Marbles '' card open claude
Invoke-Marbles 'press-desktop' press 'claude|connect-chat' 0
$pressed = $last | ConvertFrom-Json
Check 'Connect Claude Desktop' ($pressed.card.result -eq 'Claude Desktop connected') "$($pressed.card.result)"
Invoke-Marbles '' shot (Join-Path $out 'connected.png')
Invoke-Marbles '' card close
Copy-Item $claudeSettings (Join-Path $out 'claude-connected.json')
Copy-Item $desktopConfig (Join-Path $out 'desktop-connected.json')
$desktop = Get-Content $desktopConfig -Raw | ConvertFrom-Json
Check 'Claude Desktop runs the installed marbles-cli' ($desktop.mcpServers.marbles.command -eq $cli) "$($desktop.mcpServers.marbles.command)"
Check 'Claude Desktop keeps its own server' ($null -ne $desktop.mcpServers.files)
Check 'Claude Code hooks point at port 47821' ((Get-Content $claudeSettings -Raw) -match '127\.0\.0\.1:47821/claude/event')
Check 'the Marbles skill is installed' (Test-Path (Join-Path $claude 'skills\marbles\SKILL.md'))

"== gear"
Invoke-Marbles 'gear-connected' gear claude
Check 'the gear offers both disconnects' (($last -match 'Disconnect Claude Code') -and ($last -match 'Disconnect Claude Desktop'))

"== disconnect Claude Desktop from the gear"
Invoke-Marbles '' pick do:claude:disconnect-chat
Start-Sleep -Seconds 1
Copy-Item $desktopConfig (Join-Path $out 'desktop-disconnected.json')
Check 'Claude Desktop settings are back as they were' ((Read-Canon $desktopConfig) -eq $desktopBefore)
Invoke-Marbles 'gear-disconnected' gear claude
Check 'the gear now offers only Disconnect Claude Code' (($last -match 'Disconnect Claude Code') -and -not ($last -match 'Disconnect Claude Desktop'))
Invoke-Marbles 'card-again' card open claude
$again = $last | ConvertFrom-Json
$rows = @($again.sections | ForEach-Object { $_.rows } | Where-Object { $_ })
Check 'the card offers to connect Claude Desktop again' ($rows -contains 'claude|connect-chat') ($rows -join ', ')
Invoke-Marbles 'press-desktop-again' press 'claude|connect-chat' 0
Check 'Connect Claude Desktop again' ((($last | ConvertFrom-Json).card.result) -eq 'Claude Desktop connected')
Invoke-Marbles '' card close
Get-ChildItem (Join-Path $root 'data') -Filter 'marbles.*log' | Copy-Item -Destination $out

"== uninstall"
$key = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Marbles' -ErrorAction SilentlyContinue
$uninstall = $key.UninstallString
"UninstallString: $uninstall"
Check 'Windows lists Marbles under Installed apps' ([bool]$uninstall)
if ($uninstall -match '^"([^"]+)"\s*(.*)$') {
    $exe = $Matches[1]
    $arguments = $Matches[2]
} else {
    $exe = $uninstall
    $arguments = ''
}
$watch.Restart()
$removing = Start-Process $exe -ArgumentList $arguments -PassThru
$gone = $false
for ($i = 0; $i -lt 240; $i++) {
    if (-not (Get-Process Marbles -ErrorAction SilentlyContinue) -and -not (Test-Path $current)) { $gone = $true; break }
    Start-Sleep -Milliseconds 250
}
Check 'the uninstall stops the dock and removes its folder' $gone ("{0:n1} s; left in Marbles: {1}" -f $watch.Elapsed.TotalSeconds, ((Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '))
Start-Sleep -Seconds 3
Save-Screen 'after-uninstall' 900
if (-not $removing.HasExited) {
    "the uninstaller waits on its 'removed' dialog; closing it"
    $removing.Kill()
}
Copy-Item $claudeSettings (Join-Path $out 'claude-uninstalled.json') -ErrorAction SilentlyContinue
Copy-Item $desktopConfig (Join-Path $out 'desktop-uninstalled.json') -ErrorAction SilentlyContinue
Check 'Claude Code settings are back as they were' ((Read-Canon $claudeSettings) -eq $claudeBefore)
Check 'the Marbles skill is gone' (-not (Test-Path (Join-Path $claude 'skills\marbles')))
Check 'Claude Desktop settings are back as they were' ((Read-Canon $desktopConfig) -eq $desktopBefore)
"backups left: " + ((Get-ChildItem $claude, $store -Filter '*.bak-smartdock*' | ForEach-Object Name) -join ', ')

"== results"
$results
Stop-Transcript | Out-Null
[IO.File]::WriteAllText((Join-Path $out 'results.txt'), ($results -join "`r`n"), $utf8)
Set-Content (Join-Path $out 'done.txt') 'done'
shutdown /s /t 3
