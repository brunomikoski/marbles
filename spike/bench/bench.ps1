param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\Marbles.exe'),
    [int]$Port = 47890,
    [int]$Warmup = 20,
    [int]$Window = 60,
    [string[]]$Parts = @('alone', 'economy', 'busy', 'real'),
    [string[]]$Marbles = @('clocks', 'calendar', 'weather', 'markets', 'media', 'quick', 'claude', 'codex', 'antigravity', 'feedback'),
    [string]$Out
)

$ErrorActionPreference = 'Stop'
Add-Type -Path (Join-Path $PSScriptRoot 'Probe.cs')
$Exe = (Resolve-Path $Exe).Path
$dir = Split-Path $Exe
$cli = Join-Path $dir 'marbles-cli.exe'
if (-not $Out) {
    $Out = Join-Path $dir "bench-$(Get-Date -Format yyyyMMdd-HHmm).jsonl"
}
$mhz = [Microsoft.Win32.Registry]::GetValue('HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0', '~MHz', 0)
$native = 'clocks', 'calendar', 'weather', 'markets', 'media', 'quick', 'claude', 'codex', 'antigravity'
$gameTitle = 'Marbles bench fullscreen'

function Get-State([int]$On = $Port) {
    $env:SMART_DOCK_PORT = "$On"
    $text = & $cli state 2>$null
    if ($LASTEXITCODE -ne 0) {
        return $null
    }
    $text | ConvertFrom-Json
}

function Wait-State([scriptblock]$Test, [string]$What, [int]$Seconds = 15) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $state = Get-State
        if ($state -and (& $Test $state)) {
            return $true
        }
        Start-Sleep -Milliseconds 200
    }
    Write-Warning "timed out waiting for $What"
    $false
}

function Start-Dock([string[]]$Lanes) {
    Remove-Item (Join-Path $dir "marbles.$Port.state.json"), (Join-Path $dir "marbles.$Port.version") -ErrorAction SilentlyContinue
    $json = ($Lanes | ForEach-Object { '[' + (($_ -split ',' | ForEach-Object { '"' + $_ + '"' }) -join ',') + ']' }) -join ','
    $settings = '{"dock":{"lanes":[' + $json + '],"auto_detect":false,"offered":["feedback"]}}'
    Set-Content (Join-Path $dir "marbles.$Port.settings.json") $settings -Encoding utf8NoBOM
    $appData = Join-Path $dir "marbles.$Port.appdata"
    New-Item -ItemType Directory -Force (Join-Path $appData 'Claude\claude-code-sessions\account\org') | Out-Null
    $realAppData = $env:APPDATA
    $env:SMART_DOCK_PORT = "$Port"
    $env:APPDATA = $appData
    $process = Start-Process $Exe -PassThru
    $env:APPDATA = $realAppData
    $read = Wait-State { param($s) @($s.bars | Where-Object { $null -eq $_.free }).Count -eq 0 } 'the bench dock to read its taskbars'
    if (-not $read) {
        throw 'the bench dock did not start'
    }
    $process
}

function Stop-Dock([System.Diagnostics.Process]$Process) {
    $env:SMART_DOCK_PORT = "$Port"
    & $cli quit 2>$null | Out-Null
    if (-not $Process.WaitForExit(5000)) {
        $Process.Kill()
    }
}

function Get-GpuMemory([int]$ProcessId) {
    $paths = "\GPU Process Memory(pid_$($ProcessId)_*)\Dedicated Usage", "\GPU Process Memory(pid_$($ProcessId)_*)\Total Committed"
    try {
        $samples = (Get-Counter $paths -ErrorAction Stop).CounterSamples
    }
    catch {
        return @(0, 0)
    }
    $dedicated = ($samples | Where-Object Path -Like '*dedicated usage' | Measure-Object CookedValue -Sum).Sum
    $committed = ($samples | Where-Object Path -Like '*total committed' | Measure-Object CookedValue -Sum).Sum
    @($dedicated, $committed)
}

function Update-Children($Snapshot, [int]$Root, [hashtable]$Seen, [bool]$Initial) {
    $family = @{ $Root = $Snapshot[$Root].Created }
    $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($proc in $Snapshot.Values) {
            if ($family.ContainsKey($proc.Pid)) {
                continue
            }
            if (-not $family.ContainsKey($proc.Parent)) {
                continue
            }
            if ($proc.Created -lt $family[$proc.Parent]) {
                continue
            }
            $family[$proc.Pid] = $proc.Created
            $grew = $true
            $key = "$($proc.Pid):$($proc.Created)"
            if (-not $Seen.ContainsKey($key)) {
                $first = 0
                if ($Initial) {
                    $first = $proc.Cycles
                }
                $Seen[$key] = @{ Name = $proc.Name; First = $first; Last = $proc.Cycles }
            }
            $Seen[$key].Last = $proc.Cycles
        }
    }
}

function Update-Threads($Proc, [hashtable]$Seen, [bool]$Initial) {
    foreach ($thread in $Proc.ThreadSwitches.GetEnumerator()) {
        if (-not $Seen.ContainsKey($thread.Key)) {
            $first = 0
            if ($Initial) {
                $first = $thread.Value
            }
            $Seen[$thread.Key] = @{ First = $first; Last = $thread.Value }
        }
        $Seen[$thread.Key].Last = $thread.Value
    }
}

function Get-Log([int]$DockPid, [int]$On) {
    $name = "marbles.$On.log"
    if ($On -eq 47821) {
        $name = 'marbles.log'
    }
    Join-Path (Split-Path (Get-Process -Id $DockPid).Path) $name
}

function Get-LogLines([string]$Path) {
    if (-not (Test-Path $Path)) {
        return @()
    }
    @(Get-Content $Path)
}

function Measure-Dock([int]$DockPid, [string]$Name, [int]$Seconds, [int]$On = $Port, [scriptblock]$Every, [scriptblock]$Begin) {
    $before = Get-State $On
    $log = Get-Log $DockPid $On
    Start-Sleep -Seconds 1
    $logged = (Get-LogLines $log).Count
    $snapshot = [Probe]::Snapshot()
    $first = $snapshot[$DockPid]
    $dwm = $snapshot.Values | Where-Object Name -EQ 'dwm.exe' | Sort-Object Ws -Descending | Select-Object -First 1
    $dwmFirst = $dwm.Cycles
    $children = @{}
    Update-Children $snapshot $DockPid $children $true
    $threads = @{}
    Update-Threads $first $threads $true
    if ($Begin) {
        & $Begin
    }
    $peak = $first.PrivateBytes
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $tick = 0
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        Start-Sleep -Milliseconds 1000
        $tick++
        if ($Every -and $tick % 5 -eq 0) {
            & $Every
        }
        $snapshot = [Probe]::Snapshot()
        $peak = [Math]::Max($peak, $snapshot[$DockPid].PrivateBytes)
        Update-Children $snapshot $DockPid $children $false
        Update-Threads $snapshot[$DockPid] $threads $false
    }
    $elapsed = $clock.Elapsed.TotalSeconds
    $changes = @(Get-LogLines $log | Select-Object -Skip $logged | Where-Object { $_ -match 'free space on' }).Count
    $last = $snapshot[$DockPid]
    $dwmLast = $snapshot[$dwm.Pid].Cycles
    $gui = [Probe]::Gui($DockPid)
    $gpu = Get-GpuMemory $DockPid
    $after = Get-State $On
    $minutes = $elapsed / 60
    $childCycles = ($children.Values | ForEach-Object { $_.Last - $_.First } | Measure-Object -Sum).Sum
    $record = [ordered]@{
        name                   = $Name
        seconds                = [Math]::Round($elapsed, 1)
        resting                = "$($before.resting) -> $($after.resting)"
        shown                  = @($after.islands | ForEach-Object { ($_.ids -join '+') + ': ' + ($_.status.texts -join ' | ') })
        taskbar_changes        = $changes
        cpu_ms                 = [Math]::Round(($last.Cycles - $first.Cycles) / ($mhz * 1000), 1)
        cpu_ms_per_min         = [Math]::Round(($last.Cycles - $first.Cycles) / ($mhz * 1000) / $minutes, 2)
        cpu_tick_ms_per_min    = [Math]::Round(($last.Ticks - $first.Ticks) / 10000 / $minutes, 1)
        wakeups_per_min        = [Math]::Round((($threads.Values | ForEach-Object { $_.Last - $_.First } | Measure-Object -Sum).Sum) / $minutes, 1)
        children               = $children.Count
        children_cpu_ms_per_min = [Math]::Round($childCycles / ($mhz * 1000) / $minutes, 1)
        dwm_cpu_ms_per_min     = [Math]::Round(($dwmLast - $dwmFirst) / ($mhz * 1000) / $minutes, 1)
        private_mb             = [Math]::Round($last.PrivateBytes / 1MB, 1)
        peak_private_mb        = [Math]::Round($peak / 1MB, 1)
        private_ws_mb          = [Math]::Round($last.PrivateWs / 1MB, 1)
        ws_mb                  = [Math]::Round($last.Ws / 1MB, 1)
        threads                = $last.Threads
        handles                = $last.Handles
        gdi                    = $gui[0]
        user                   = $gui[1]
        gpu_dedicated_mb       = [Math]::Round($gpu[0] / 1MB, 1)
        gpu_committed_mb       = [Math]::Round($gpu[1] / 1MB, 1)
    }
    $record | ConvertTo-Json -Compress -Depth 4 | Add-Content $Out -Encoding utf8NoBOM
    Write-Host ("{0,-24} cpu {1,7} ms/min  wake {2,6}/min  children {3,6} ms/min  priv {4,5} MB  privWS {5,5} MB  gpu {6,5} MB  taskbar {7,3}  [{8}]" -f $Name, $record.cpu_ms_per_min, $record.wakeups_per_min, $record.children_cpu_ms_per_min, $record.private_mb, $record.private_ws_mb, $record.gpu_committed_mb, $record.taskbar_changes, $record.resting)
}

function Find-Game {
    [Probe]::FindWindow([NullString]::Value, $gameTitle)
}

function Send-Claude([string]$Event, [string]$Extra = '') {
    $body = '{"hook_event_name":"' + $Event + '","session_id":"bench","cwd":"D:/Projects/Personal/bench"' + $Extra + '}'
    Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$Port/claude/event?entry=cli&attended=1" -Body $body -ContentType 'application/json' | Out-Null
}

Write-Host "bench: $Exe, port $Port, warmup $Warmup s, window $Window s, $mhz MHz, out $Out"

if ($Parts -contains 'alone') {
    foreach ($id in @('sim') + $Marbles + @('sim')) {
        $dock = Start-Dock @($id)
        Start-Sleep -Seconds $Warmup
        $label = "alone:$id"
        if ($id -eq 'sim') {
            $label = 'alone:empty dock'
        }
        Measure-Dock $dock.Id $label $Window
        Stop-Dock $dock
    }
}

if ($Parts -contains 'economy') {
    $dock = Start-Dock $native
    Start-Sleep -Seconds $Warmup
    Measure-Dock $dock.Id 'all:awake' ($Window * 2)
    $helper = '"' + (Join-Path $PSScriptRoot 'fullscreen.ps1') + '"'
    $game = Start-Process (Get-Process -Id $PID).Path -ArgumentList '-NoProfile', '-File', $helper, '-Title', "`"$gameTitle`"" -PassThru
    if (Wait-State { param($s) $s.resting -eq 'fullscreen' } 'the stand-in game in front') {
        Start-Sleep -Seconds 2
        [Probe]::ShowWindow((Find-Game), 6) | Out-Null
        if (Wait-State { param($s) $s.resting -eq 'economy' } 'economy mode') {
            Start-Sleep -Seconds 3
            Measure-Dock $dock.Id 'all:economy' ($Window * 2)
        }
        [Probe]::Front((Find-Game))
        if (Wait-State { param($s) $s.resting -eq 'fullscreen' } 'the stand-in game back in front') {
            Start-Sleep -Seconds 3
            Measure-Dock $dock.Id 'all:fullscreen' ([Math]::Min($Window, 30))
        }
    }
    Stop-Process -Id $game.Id -ErrorAction SilentlyContinue
    if (Wait-State { param($s) $null -eq $s.resting } 'the dock awake again') {
        Measure-Dock $dock.Id 'all:after-game' 30
    }
    Stop-Dock $dock
}

if ($Parts -contains 'busy') {
    $dock = Start-Dock @('claude')
    Start-Sleep -Seconds 5
    Send-Claude 'UserPromptSubmit' ',"prompt":"bench"'
    $script:turn = 0
    $work = {
        $script:turn++
        Send-Claude 'PreToolUse' (',"tool_name":"Bash","tool_use_id":"t' + $script:turn + '"')
    }
    Measure-Dock $dock.Id 'busy:claude-working' $Window -Every $work
    Send-Claude 'Stop' ',"stop_hook_active":false'
    Start-Sleep -Seconds 3
    Measure-Dock $dock.Id 'busy:claude-done' $Window
    Stop-Dock $dock

    $dock = Start-Dock @('weather')
    Start-Sleep -Seconds $Warmup
    $env:SMART_DOCK_PORT = "$Port"
    $open = { & $cli card open weather | Out-Null }
    foreach ($take in 1..3) {
        Measure-Dock $dock.Id "busy:weather-card-once-$take" 15 -Begin $open
    }
    Stop-Dock $dock
}

if ($Parts -contains 'real') {
    $listener = Get-NetTCPConnection -LocalPort 47821 -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($listener) {
        Measure-Dock $listener.OwningProcess 'real-dock' ($Window * 3) -On 47821
    }
    else {
        Write-Warning 'no real dock on 47821'
    }
}

Write-Host "done: $Out"
