param(
    [Parameter(Position = 0, Mandatory)]
    [string]$Version,
    [switch]$Send,
    [switch]$Invite,
    [string]$To,
    [switch]$Local
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$api = 'https://marbles.bar'
$secrets = Join-Path $root '.env.local'
if ($Local) {
    $api = 'http://127.0.0.1:8787'
    $secrets = Join-Path $PSScriptRoot '.dev.vars'
}

$key = (Select-String -Path $secrets -Pattern '^RELEASE_KEY=(.+)$' -ErrorAction SilentlyContinue).Matches.Groups[1].Value
if (-not $key) {
    throw "Put RELEASE_KEY=<key> in $secrets first. README.md, 'Release emails', says how."
}

$lines = Get-Content (Join-Path $root 'CHANGELOG.md')
function Get-Section([string]$Name) {
    $start = 0..($lines.Count - 1) | Where-Object { $lines[$_] -match "^## \[$([regex]::Escape($Name))\]" } | Select-Object -First 1
    if ($null -eq $start) {
        return ''
    }
    $end = ($start + 1)..($lines.Count) | Where-Object { $_ -eq $lines.Count -or $lines[$_] -match '^## ' } | Select-Object -First 1
    (($lines | Select-Object -Skip ($start + 1) -First ($end - $start - 1)) -join "`n").Trim()
}

$notes = Get-Section $Version
if (-not $notes) {
    if ($Send) {
        throw "CHANGELOG.md has no '## [$Version]' section. Release it first."
    }
    Write-Host "CHANGELOG.md has no [$Version] section yet; previewing with Unreleased."
    $notes = Get-Section 'Unreleased'
}

$body = @{ version = $Version; notes = $notes }
if ($Invite) {
    $body.kind = 'invite'
}
if ($To) {
    $body.to = $To
} elseif (-not $Send) {
    $body.dry = $true
}

$answer = Invoke-RestMethod -Method Post -Uri "$api/v1/release" -Headers @{ Authorization = "Bearer $key" } -ContentType 'application/json; charset=utf-8' -Body ([Text.Encoding]::UTF8.GetBytes(($body | ConvertTo-Json -Compress)))

if ($body.dry) {
    $out = Join-Path $PSScriptRoot 'reports'
    New-Item -ItemType Directory -Force $out | Out-Null
    foreach ($preview in $answer.previews) {
        $file = Join-Path $out "mail-$($preview.kind).html"
        Set-Content -Path $file -Value $preview.html -Encoding utf8NoBOM
        Write-Host "$($preview.kind): $($preview.subject)"
        Write-Host "  $file"
    }
    Write-Host ''
    if (-not $answer.audience) {
        Write-Host "Nobody is due an email for $Version."
        return
    }
    Write-Host "Due an email for ${Version}:"
    $answer.audience | Format-Table email, kind -AutoSize
    if ($Invite) {
        Write-Host "Send with: ./mail.ps1 $Version -Invite -Send"
        return
    }
    Write-Host "Send with: ./mail.ps1 $Version -Send"
    return
}

foreach ($email in $answer.sent) {
    Write-Host "Sent to $email"
}
foreach ($failure in $answer.failed) {
    Write-Host "Not sent to $($failure.email): $($failure.error)"
}
if (-not $answer.sent -and -not $answer.failed) {
    Write-Host "Nobody is due an email for $Version."
}
