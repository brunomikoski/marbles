param([switch]$Local)

$ErrorActionPreference = 'Stop'

$target = '--remote'
$stateFile = Join-Path $PSScriptRoot 'watch-state.json'
if ($Local) {
    $target = '--local'
    $stateFile = Join-Path $PSScriptRoot 'watch-state.local.json'
}

$listed = 6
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
$signupsSince = 0
$crashesSince = 0
if ($state) {
    $signupsSince = [long]$state.signups
    $crashesSince = [long]$state.crashes
}

Push-Location $PSScriptRoot
try {
    $results = Invoke-Query (
        "select count(*) as total, coalesce(sum(added_at > $signupsSince), 0) as fresh from waitlist; " +
        "select email, added_at from waitlist order by added_at desc limit $listed; " +
        "select count(*) as fresh from reports where kind = 'crash' and created_at > $crashesSince; " +
        "select id, email, version, created_at from reports where kind = 'crash' order by created_at desc limit $listed;")
} finally {
    Pop-Location
}
$signups = @($results[1].results)
$crashes = @($results[3].results)
$newest = [ordered]@{ signups = (Get-Newest $signups 'added_at'); crashes = (Get-Newest $crashes 'created_at') }

if (-not $state) {
    $newest | ConvertTo-Json | Set-Content $stateFile -Encoding utf8
    'Watching from now on: the next new sign-up or crash report shows as a marble.'
    return
}

$written = @()
$freshSignups = [int]$results[0].results[0].fresh
if ($freshSignups -gt 0) {
    $title = 'New sign-up'
    if ($freshSignups -gt 1) {
        $title = "$freshSignups new sign-ups"
    }
    $agenda = @()
    foreach ($row in $signups) {
        $agenda += New-Line "s$($agenda.Count + 1)" $row.added_at $signupsSince $row.email
    }
    Write-Package 'beta-signups' ([ordered]@{
            kind     = 'own'
            title    = 'Beta sign-ups'
            summary  = 'New emails on the beta waitlist'
            accent   = '#4f8cff'
            icon     = $signupIcon
            show_for = 'seen'
            parts    = @(@('glyph', 'icon'), @('title', $title), @('detail', "$($results[0].results[0].total) total"))
            agenda   = $agenda
        })
    $written += 'beta-signups'
}

$freshCrashes = [int]$results[2].results[0].fresh
if ($freshCrashes -gt 0) {
    $title = 'New crash'
    if ($freshCrashes -gt 1) {
        $title = "$freshCrashes new crashes"
    }
    $agenda = @()
    foreach ($row in $crashes) {
        $name = $row.email
        if ($row.version) {
            $name = "v$($row.version) $dot $($row.email)"
        }
        $agenda += New-Line "c$($agenda.Count + 1)" $row.created_at $crashesSince $name
    }
    $parts = @(@('glyph', 'icon'), @('title', $title))
    if ($crashes[0].version) {
        $parts += , @('detail', "v$($crashes[0].version)")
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
        })
    $written += 'crash-reports'
}

$newest | ConvertTo-Json | Set-Content $stateFile -Encoding utf8
if ($written.Count -eq 0) {
    'No new sign-ups or crash reports.'
    return
}
foreach ($id in $written) {
    Test-Package $id
}
"Shown: $($written -join ', ')"
