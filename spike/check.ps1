[CmdletBinding()]
param(
    [switch]$CardsOnly,
    [switch]$WidgetsOnly,
    [switch]$Site
)

$ErrorActionPreference = 'Stop'
$total = [Diagnostics.Stopwatch]::StartNew()

function Invoke-MarblesCheck([string]$Name, [string]$Tool, [string[]]$Arguments, [string[]]$Required = @()) {
    $elapsed = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "Checking $Name..." -NoNewline
    $output = & $Tool @Arguments 2>&1
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        Write-Host ' failed'
        if ($Tool -eq 'cargo' -and $Arguments[0] -eq 'test' -and $VerbosePreference -eq 'SilentlyContinue') {
            $start = [array]::IndexOf(@($output), 'failures:')
            if ($start -gt 0) {
                Write-Host 'Use -Verbose for the full test log.'
                $output = $output[$start..($output.Count - 1)]
            }
        }
        $output | ForEach-Object { Write-Host $_ }
        throw "$Name failed with exit code $code"
    }
    $detail = ''
    if ($Tool -eq 'cargo' -and $Arguments[0] -eq 'test') {
        $passed = 0
        foreach ($line in $output) {
            if ($line -match '^test result: ok\. (\d+) passed') {
                $passed += [int]$Matches[1]
            }
        }
        if ($passed -eq 0) {
            throw "No tests ran for $Name. Check the test filter."
        }
        foreach ($prefix in $Required) {
            if (-not ($output -match "^test $([regex]::Escape($prefix)).* \.\.\. ok$")) {
                throw "No tests ran for $prefix in $Name. Check the test filter."
            }
        }
        $detail = " ($passed tests)"
    }
    if ($Tool -eq 'npm' -and $Arguments[0] -eq 'test') {
        foreach ($line in $output) {
            if (($line -replace '\x1b\[[0-9;]*m', '') -match '^\s*Tests\s+(\d+) passed') {
                $detail = " ($($Matches[1]) tests)"
            }
        }
    }
    Write-Host (' passed{0} in {1:N1}s' -f $detail, $elapsed.Elapsed.TotalSeconds)
}

Push-Location -LiteralPath $PSScriptRoot
try {
    $desktop = @()
    if (-not $WidgetsOnly -or $CardsOnly) { $desktop += 'agent_card_' }
    if (-not $CardsOnly -or $WidgetsOnly) { $desktop += 'widget_ui_' }
    if ($CardsOnly -or $WidgetsOnly) {
        $unit = @(
            'card::tests::', 'group::tests::', 'shade::tests::', 'island::tests::', 'status::tests::',
            'control::tests::', 'draw::tests::', 'popup::tests::', 'tally::tests::'
        )
        if ($CardsOnly) {
            $unit += @(
                'integrations::agent::', 'integrations::parity::', 'integrations::claude::',
                'integrations::codex::', 'integrations::antigravity::', 'integrations::connected::',
                'codex_watch::', 'desktop::tests::'
            )
        }
        if ($WidgetsOnly) {
            $unit += @(
                'integrations::clocks::', 'integrations::calendar::', 'integrations::markets::',
                'integrations::weather::', 'integrations::hardware::', 'media::tests::',
                'integrations::news::', 'integrations::report::', 'integrations::welcome::',
                'integrations::custom::', 'sheet::tests::', 'menu::tests::', 'settings::tests::',
                'catalog::tests::', 'weather_art::tests::', 'hardware::tests::', 'refresh::tests::',
                'zone::tests::', 'paste::tests::', 'toggles::tests::', 'login::tests::', 'fetch::tests::'
            )
        }
        Invoke-MarblesCheck 'selected Rust tests' cargo (@('test', '--locked', '--quiet', '--bin', 'Marbles', '--') + $unit)
    } else {
        Invoke-MarblesCheck 'Rust formatting' cargo @('fmt', '--check')
        Invoke-MarblesCheck 'Clippy' cargo @('clippy', '--locked', '--all-targets', '--', '-D', 'warnings')
        Invoke-MarblesCheck 'Rust tests' cargo @('test', '--locked', '--quiet')
    }
    Invoke-MarblesCheck 'Windows UI' cargo (@('test', '--locked', '--test', 'dock', '--', '--ignored', '--test-threads=1') + $desktop) -Required $desktop
    if ($Site) {
        Set-Location -LiteralPath (Join-Path $PSScriptRoot '../server')
        Invoke-MarblesCheck 'site types' npm @('run', 'check')
        Invoke-MarblesCheck 'site tests' npm @('test')
    }
    Write-Host ('Quick checks passed in {0:N1}s. Release checks are separate.' -f $total.Elapsed.TotalSeconds)
} finally {
    Pop-Location
}
