param(
    [Parameter(Position = 0)]
    [string]$Id,
    [switch]$Local
)

$ErrorActionPreference = 'Stop'

$target = '--remote'
if ($Local) {
    $target = '--local'
}

function Invoke-Query([string]$Sql) {
    $output = npx wrangler d1 execute marbles $target --json --command $Sql
    if ($LASTEXITCODE -ne 0) {
        throw "wrangler failed with exit code $LASTEXITCODE"
    }
    return ($output -join "`n" | ConvertFrom-Json)[0].results
}

Push-Location $PSScriptRoot
try {
    if (-not $Id) {
        $sql = "select id, kind, email, version, datetime(created_at, 'unixepoch') as sent, length(log) as log, length(dump) as dump, length(setup) as setup, substr(message, 1, 60) as message from reports order by created_at desc limit 30;"
        Invoke-Query $sql | Format-Table -AutoSize
        return
    }
    if ($Id -notmatch '^[0-9a-f-]{36}$') {
        throw "Give a report id from the list, for example: ./reports.ps1 3f2b9c1e-8a4d-4e7f-9b1a-2c5d6e7f8a9b"
    }
    $report = Invoke-Query "select * from reports where id = '$Id';"
    if (-not $report) {
        throw "There is no report $Id. Reports are deleted after 90 days."
    }
    $folder = Join-Path $PSScriptRoot "reports/$Id"
    New-Item -ItemType Directory -Force $folder | Out-Null
    Set-Content -Path (Join-Path $folder 'log.txt') -Value $report.log -NoNewline -Encoding utf8
    if ($report.message) {
        Set-Content -Path (Join-Path $folder 'message.txt') -Value $report.message -NoNewline -Encoding utf8
    }
    if ($report.setup) {
        $report.setup | ConvertFrom-Json | ConvertTo-Json -Depth 12 | Set-Content -Path (Join-Path $folder 'setup.json') -Encoding utf8
    }
    if ($report.dump) {
        $text = $report.dump.Replace('-', '+').Replace('_', '/')
        $text += '=' * ((4 - $text.Length % 4) % 4)
        [IO.File]::WriteAllBytes((Join-Path $folder 'crash.dmp'), [Convert]::FromBase64String($text))
    }
    "$($report.kind) from $($report.email), version $($report.version), saved to $folder"
} finally {
    Pop-Location
}
