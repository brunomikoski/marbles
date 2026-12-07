param([switch]$Local)

$ErrorActionPreference = 'Stop'

$target = '--remote'
$stateFile = Join-Path $PSScriptRoot 'watch-state.json'
$testers = 'https://marbles.bar/admin'
if ($Local) {
    $target = '--local'
    $stateFile = Join-Path $PSScriptRoot 'watch-state.local.json'
    $testers = 'http://127.0.0.1:8787/admin'
}

$listed = 6
$every = 10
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

$checks = @('beta-signups', 'crash-reports')
if ($env:MARBLES_ISLAND) {
    $checks = @($env:MARBLES_ISLAND)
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

function Test-Declared([string]$Id) {
    $file = Join-Path $packages "$Id.json"
    if (-not (Test-Path $file)) {
        return $false
    }
    $package = Get-Content $file -Raw | ConvertFrom-Json
    return $package.refresh.script -eq $PSCommandPath
}

function Get-Newest($Rows, [string]$Field) {
    if ($Rows.Count -eq 0) {
        return 0
    }
    return [long]$Rows[0].$Field
}

function Add-Empty($Body, [string]$Label) {
    if ($Body.agenda.Count -gt 0) {
        return $Body
    }
    $Body.Remove('agenda')
    $Body.tiles = @([ordered]@{ key = 'none'; label = $Label; value = 'None yet' })
    return $Body
}

function Get-Stage($Row) {
    if ($Row.seen_at) {
        return 'opened Marbles'
    }
    if ($Row.invited) {
        return 'invited'
    }
    return 'waiting'
}

function New-Signups([string]$Title) {
    $agenda = @()
    foreach ($row in $signups.rows) {
        $line = New-Line "s$($agenda.Count + 1)" $row.added_at $signups.since $row.email
        if (-not $line.hot) {
            $line.note = Get-Stage $row
        }
        if ($signups.opened -contains $row.email) {
            $line.hot = $true
        }
        $line.open = $testers
        $agenda += $line
    }
    $body = Add-Empty ([ordered]@{
            kind     = 'own'
            title    = 'Beta sign-ups'
            summary  = 'New emails on the beta waitlist'
            accent   = '#4f8cff'
            icon     = $signupIcon
            show_for = 'seen'
            parts    = @(@('glyph', 'icon'), @('title', $Title), @('detail', "$($signups.tally.total) total"))
            agenda   = $agenda
            refresh  = [ordered]@{ script = $PSCommandPath; every = $every }
        }) 'Sign-ups'
    $waiting = [int]$signups.tally.waiting
    if ($waiting -gt 0) {
        $body.tiles = @([ordered]@{ key = 'invite'; label = 'Waiting for an invite'; value = "$waiting"; note = 'Invite all'; open = $testers })
    }
    return $body
}

function New-Crashes([string]$Title) {
    $agenda = @()
    foreach ($row in $crashes.rows) {
        $name = $row.email
        if ($row.version) {
            $name = "v$($row.version) $dot $($row.email)"
        }
        $agenda += New-Line "c$($agenda.Count + 1)" $row.created_at $crashes.since $name
    }
    $parts = @(@('glyph', 'icon'), @('title', $Title))
    if ($crashes.rows.Count -gt 0 -and $crashes.rows[0].version) {
        $parts += , @('detail', "v$($crashes.rows[0].version)")
    }
    return Add-Empty ([ordered]@{
            kind     = 'own'
            title    = 'Crash reports'
            summary  = 'New crash reports sent from Marbles; read one with server/reports.ps1'
            accent   = '#ff5f57'
            icon     = $crashIcon
            show_for = 'seen'
            parts    = $parts
            agenda   = $agenda
            refresh  = [ordered]@{ script = $PSCommandPath; every = $every }
        }) 'Crash reports'
}

$state = $null
if (Test-Path $stateFile) {
    $state = Get-Content $stateFile -Raw | ConvertFrom-Json
}
$signups = [ordered]@{ since = 0; due = $checks -contains 'beta-signups' }
$crashes = [ordered]@{ since = 0; due = $checks -contains 'crash-reports' }
$card = ''
$stages = @{}
if ($state) {
    $signups.since = [long]$state.signups
    $crashes.since = [long]$state.crashes
    $card = "$($state.card)"
}
if ($state.stages) {
    foreach ($stage in $state.stages.PSObject.Properties) {
        $stages[$stage.Name] = $stage.Value
    }
}

$sql = @()
if ($signups.due) {
    $sql += "select count(*) as total, coalesce(sum(added_at > $($signups.since)), 0) as fresh, coalesce(sum(email not in (select email from invites)), 0) as waiting from waitlist"
    $sql += "select waitlist.email as email, waitlist.added_at as added_at, invites.email is not null as invited, invites.seen_at as seen_at from waitlist left join invites on invites.email = waitlist.email order by waitlist.added_at desc limit $listed"
}
if ($crashes.due) {
    $sql += "select count(*) as fresh from reports where kind = 'crash' and created_at > $($crashes.since)"
    $sql += "select id, email, version, created_at from reports where kind = 'crash' order by created_at desc limit $listed"
}
if ($sql.Count -eq 0) {
    "Nothing to check for $env:MARBLES_ISLAND."
    return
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

$written = @()
if ($signups.due) {
    $fresh = [int]$signups.tally.fresh
    if (-not $state) {
        $fresh = 0
        $signups.since = Get-Newest $signups.rows 'added_at'
    }
    $title = 'Watching sign-ups'
    if ($fresh -eq 1) {
        $title = 'New sign-up'
    }
    if ($fresh -gt 1) {
        $title = "$fresh new sign-ups"
    }
    $shown = [ordered]@{}
    $signups.opened = @()
    foreach ($row in $signups.rows) {
        $shown[$row.email] = Get-Stage $row
        if ($shown[$row.email] -ne 'opened Marbles') {
            continue
        }
        if (-not $stages.ContainsKey($row.email)) {
            continue
        }
        if ($stages[$row.email] -eq 'opened Marbles') {
            continue
        }
        $signups.opened += $row.email
    }
    if ($fresh -eq 0 -and $signups.opened.Count -gt 0) {
        $title = "$($signups.opened.Count) opened Marbles"
    }
    $stages = $shown
    $was = $card
    $card = "$($signups.tally.waiting) $(($shown.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ' ')"
    if ($fresh -gt 0 -or $card -ne $was -or -not (Test-Declared 'beta-signups')) {
        Write-Package 'beta-signups' (New-Signups $title)
        $written += 'beta-signups'
    }
    $signups.since = Get-Newest $signups.rows 'added_at'
}
if ($crashes.due) {
    $fresh = [int]$crashes.tally.fresh
    if (-not $state) {
        $fresh = 0
        $crashes.since = Get-Newest $crashes.rows 'created_at'
    }
    $title = 'Watching crashes'
    if ($fresh -eq 1) {
        $title = 'New crash'
    }
    if ($fresh -gt 1) {
        $title = "$fresh new crashes"
    }
    if ($fresh -gt 0 -or -not (Test-Declared 'crash-reports')) {
        Write-Package 'crash-reports' (New-Crashes $title)
        $written += 'crash-reports'
    }
    $crashes.since = Get-Newest $crashes.rows 'created_at'
}

[ordered]@{ signups = $signups.since; crashes = $crashes.since; card = $card; stages = $stages } | ConvertTo-Json | Set-Content $stateFile -Encoding utf8
if ($written.Count -eq 0) {
    'Nothing new.'
    return
}
foreach ($id in $written) {
    Test-Package $id
}
"Shown: $($written -join ', ')"
