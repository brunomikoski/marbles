param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Out
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

$metadata = cargo metadata --no-deps --format-version 1 --manifest-path (Join-Path $root 'spike/Cargo.toml') | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) {
    throw 'cargo metadata failed.'
}
$cargoVersion = $metadata.packages[0].version
if ($cargoVersion -ne $Version) {
    throw "The release is $Version but spike/Cargo.toml says $cargoVersion."
}

$lines = Get-Content (Join-Path $root 'CHANGELOG.md')
$heading = "^## \[$([regex]::Escape($Version))\]"
$start = 0..($lines.Count - 1) | Where-Object { $lines[$_] -match $heading } | Select-Object -First 1
if ($null -eq $start) {
    throw "CHANGELOG.md has no '## [$Version]' section."
}
$end = ($start + 1)..($lines.Count) | Where-Object { $_ -eq $lines.Count -or $lines[$_] -match '^## ' } | Select-Object -First 1
$notes = (($lines | Select-Object -Skip ($start + 1) -First ($end - $start - 1)) -join "`n").Trim()
if (-not $notes) {
    throw "The '## [$Version]' section of CHANGELOG.md is empty."
}

Set-Content -Path $Out -Value $notes -Encoding utf8NoBOM
Write-Output "Release $Version checked; notes written to $Out."
