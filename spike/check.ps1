param(
    [switch]$CardsOnly,
    [switch]$Site
)

$ErrorActionPreference = 'Stop'
$total = [Diagnostics.Stopwatch]::StartNew()

function Invoke-MarblesCheck([string]$Name, [string]$Tool, [string[]]$Arguments) {
    $elapsed = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "Checking $Name..." -NoNewline
    $output = & $Tool @Arguments 2>&1
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        Write-Host ' failed'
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
    if ($CardsOnly) {
        Invoke-MarblesCheck 'agent state and card logic' cargo @(
            'test', '--locked', '--quiet', '--bin', 'Marbles', '--',
            'integrations::agent::', 'integrations::parity::', 'integrations::claude::',
            'integrations::codex::', 'integrations::antigravity::', 'integrations::connected::',
            'codex_watch::', 'desktop::tests::', 'group::tests::', 'card::tests::'
        )
    } else {
        Invoke-MarblesCheck 'Rust formatting' cargo @('fmt', '--check')
        Invoke-MarblesCheck 'Clippy' cargo @('clippy', '--locked', '--all-targets', '--', '-D', 'warnings')
        Invoke-MarblesCheck 'Rust tests' cargo @('test', '--locked', '--quiet')
    }
    Invoke-MarblesCheck 'agent cards on this desktop' cargo @('test', '--locked', '--test', 'dock', '--', '--ignored', 'agent_card_', '--test-threads=1')
    if ($Site) {
        Set-Location -LiteralPath (Join-Path $PSScriptRoot '../server')
        Invoke-MarblesCheck 'site types' npm @('run', 'check')
        Invoke-MarblesCheck 'site tests' npm @('test')
    }
    Write-Host ('Quick checks passed in {0:N1}s. Release checks are separate.' -f $total.Elapsed.TotalSeconds)
} finally {
    Pop-Location
}
