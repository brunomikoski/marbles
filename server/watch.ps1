param([switch]$Local)

$ErrorActionPreference = 'Stop'

$target = '--remote'
$stateFile = Join-Path $PSScriptRoot 'watch-state.json'
if ($Local) {
    $target = '--local'
    $stateFile = Join-Path $PSScriptRoot 'watch-state.local.json'
}

$listed = 6
$slack = 60
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$dot = [char]0x00B7
$signupIcon = 'M9 3a4 4 0 1 1 0 8a4 4 0 1 1 0-8zM1 21a8 8 0 0 1 16 0zM19 8h2v3h3v2h-3v3h-2v-3h-3v-2h3z'
$crashIcon = [ordered]@{ path = 'M12 2 23 21H1zM11 9h2v6h-2zM11 17h2v2h-2z'; rule = 'evenodd' }

$cli = Join-Path $env:LOCALAPPDATA 'Marbles\current\marbles-cli.exe'
$packages = Join-Path $env:LOCALAPPDATA 'Marbles\data\packages'
if (-not (Test-Path $cli)) {
    $release = Join-Path $PSScriptRoot '..\spike\target\release'
    $cli = Join-Path $release 'marbles-cli.exe'
    $packages = Join-Path $release 'packages'
}

function Invoke-Query([string]$Sql) {
    $output = npx wrangler d1 execute marbles $target --json --command $Sql
    if ($LASTEXITCODE -ne 0) {
        throw "wrangler failed with exit code $LASTEXITCODE"
    }
    return ($output -join "`n" | ConvertFrom-Json)
}

function Format-When([long]$At) {
    $when = [DateTimeOffset]::FromUnixTimeSeconds($At).LocalDateTime
    $culture = [Globalization.CultureInfo]::InvariantCulture
    if ($when.Date -eq (Get-Date).Date) {
        return $when.ToString('HH:mm', $culture)
    }
    return $when.ToString('d MMM HH:mm', $culture)
}

function New-Line([string]$Key, [long]$At, [long]$Since, [string]$Name) {
    $line = [ordered]@{ key = $Key; when = Format-When $At; name = $Name }
    if ($At -le $Since) {
        return $line
    }
    $line.note = 'new'
    $line.hot = $true
    return $line
}

function New-Fields([string]$Label) {
    $choices = @(
        [ordered]@{ value = '5'; label = '5 minutes' },
        [ordered]@{ value = '10'; label = '10 minutes' },
        [ordered]@{ value = '30'; label = '30 minutes' },
        [ordered]@{ value = '60'; label = '1 hour' }
    )
    return @(
        [ordered]@{ key = 'check'; label = $Label; description = 'server/watch.ps1 asks the database from a Windows scheduled task'; kind = 'toggle'; default = $true },
        [ordered]@{ key = 'every'; label = 'Check every'; kind = 'pick'; choices = $choices; default = '10' }
    )
}

function Get-Plan([string]$Id) {
    $ErrorActionPreference = 'Continue'
    $plan = @{ check = $true; every = 10 }
    if (-not (Test-Path $cli)) {
        return $plan
    }
    $answer = & $cli settings "island/$Id" 2>$null
    if ($LASTEXITCODE -ne 0) {
        return $plan
    }
    $values = ($answer | ConvertFrom-Json).values
    if ($null -ne $values.check) {
        $plan.check = [bool]$values.check
    }
    if ($null -ne $values.every) {
        $plan.every = [int]$values.every
    }
    return $plan
}

function Test-Due($Plan, [long]$Checked) {
    if (-not $Plan.check) {
        return $false
    }
    return ($now - $Checked) -ge ($Plan.every * 60 - $slack)
}

function Write-Package([string]$Id, $Body) {
    New-Item -ItemType Directory -Force $packages | Out-Null
    $file = Join-Path $packages "$Id.json"
    Set-Content "$file.tmp" ($Body | ConvertTo-Json -Depth 6) -Encoding utf8
    Move-Item "$file.tmp" $file -Force
}

function Test-Package([string]$Id) {
    $answer = & $cli send "package/$Id" '{}'
    if ($LASTEXITCODE -ne 0) {
        throw "Marbles did not take $Id.json: $answer"
    }
}

function Get-Newest($Rows, [string]$Field) {
    if ($Rows.Count -eq 0) {
        return 0
    }
    return [long]$Rows[0].$Field
}

$state = $null
if (Test-Path $stateFile) {
    $state = Get-Content $stateFile -Raw | ConvertFrom-Json
}
$signups = [ordered]@{ since = 0; checked = 0; due = $true }
$crashes = [ordered]@{ since = 0; checked = 0; due = $true }
if ($state) {
    $signups.since = [long]$state.signups
    $signups.checked = [long]$state.signupsChecked
    $signups.due = Test-Due (Get-Plan 'beta-signups') $signups.checked
    $crashes.since = [long]$state.crashes
    $crashes.checked = [long]$state.crashesChecked
    $crashes.due = Test-Due (Get-Plan 'crash-reports') $crashes.checked
}
if (-not $signups.due -and -not $crashes.due) {
    'Nothing due: each check waits for its "Check every" time, and a check turned off in its gear never runs.'
    return
}

$sql = @()
if ($signups.due) {
    $sql += "select count(*) as total, coalesce(sum(added_at > $($signups.since)), 0) as fresh from waitlist"
    $sql += "select email, added_at from waitlist order by added_at desc limit $listed"
}
if ($crashes.due) {
    $sql += "select count(*) as fresh from reports where kind = 'crash' and created_at > $($crashes.since)"
    $sql += "select id, email, version, created_at from reports where kind = 'crash' order by created_at desc limit $listed"
}
Push-Location $PSScriptRoot
try {
    $results = @(Invoke-Query (($sql -join '; ') + ';'))
} finally {
    Pop-Location
}
$at = 0
if ($signups.due) {
    $signups.tally = $results[0].results[0]
    $signups.rows = @($results[1].results)
    $at = 2
}
if ($crashes.due) {
    $crashes.tally = $results[$at].results[0]
    $crashes.rows = @($results[$at + 1].results)
}

function Save-State {
    [ordered]@{
        signups        = $signups.since
        signupsChecked = $signups.checked
        crashes        = $crashes.since
        crashesChecked = $crashes.checked
    } | ConvertTo-Json | Set-Content $stateFile -Encoding utf8
}

if (-not $state) {
    $signups.since = Get-Newest $signups.rows 'added_at'
    $signups.checked = $now
    $crashes.since = Get-Newest $crashes.rows 'created_at'
    $crashes.checked = $now
    Save-State
    'Watching from now on: the next new sign-up or crash report shows as a marble.'
    return
}

$written = @()
if ($signups.due) {
    $fresh = [int]$signups.tally.fresh
    if ($fresh -gt 0) {
        $title = 'New sign-up'
        if ($fresh -gt 1) {
            $title = "$fresh new sign-ups"
        }
        $agenda = @()
        foreach ($row in $signups.rows) {
            $agenda += New-Line "s$($agenda.Count + 1)" $row.added_at $signups.since $row.email
        }
        Write-Package 'beta-signups' ([ordered]@{
                kind     = 'own'
                title    = 'Beta sign-ups'
                summary  = 'New emails on the beta waitlist'
                accent   = '#4f8cff'
                icon     = $signupIcon
                show_for = 'seen'
                parts    = @(@('glyph', 'icon'), @('title', $title), @('detail', "$($signups.tally.total) total"))
                agenda   = $agenda
                fields   = New-Fields 'Check for new sign-ups'
            })
        $written += 'beta-signups'
    }
    $signups.since = Get-Newest $signups.rows 'added_at'
    $signups.checked = $now
}

if ($crashes.due) {
    $fresh = [int]$crashes.tally.fresh
    if ($fresh -gt 0) {
        $title = 'New crash'
        if ($fresh -gt 1) {
            $title = "$fresh new crashes"
        }
        $agenda = @()
        foreach ($row in $crashes.rows) {
            $name = $row.email
            if ($row.version) {
                $name = "v$($row.version) $dot $($row.email)"
            }
            $agenda += New-Line "c$($agenda.Count + 1)" $row.created_at $crashes.since $name
        }
        $parts = @(@('glyph', 'icon'), @('title', $title))
        if ($crashes.rows[0].version) {
            $parts += , @('detail', "v$($crashes.rows[0].version)")
        }
        Write-Package 'crash-reports' ([ordered]@{
                kind     = 'own'
                title    = 'Crash reports'
                summary  = 'New crash reports sent from Marbles; read one with server/reports.ps1'
                accent   = '#ff5f57'
                icon     = $crashIcon
                show_for = 'seen'
                parts    = $parts
                agenda   = $agenda
                fields   = New-Fields 'Check for new crash reports'
            })
        $written += 'crash-reports'
    }
    $crashes.since = Get-Newest $crashes.rows 'created_at'
    $crashes.checked = $now
}

Save-State
if ($written.Count -eq 0) {
    'Nothing new.'
    return
}
foreach ($id in $written) {
    Test-Package $id
}
"Shown: $($written -join ', ')"
