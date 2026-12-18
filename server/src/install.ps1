& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $setup = Join-Path $env:TEMP 'Marbles-win-Setup.exe'
    $cli = Join-Path $env:LOCALAPPDATA 'Marbles\current\marbles-cli.exe'
    $policy = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' -ErrorAction SilentlyContinue
    if ($policy.VerifiedAndReputablePolicyState -eq 1) {
        Write-Host "Marbles can't install on this PC yet. Windows' Smart App Control is on, and it runs only signed apps: Marbles isn't signed with a certificate yet."
        Write-Host 'To try it now, open Windows Security, then App & browser control, then Smart App Control settings, and pick Off. Then paste this line again.'
        Write-Host "Some Windows 11 versions can't turn Smart App Control back on without resetting Windows, so run Windows Update first."
        return
    }
    Write-Host 'Downloading the latest Marbles...'
    try {
        Invoke-WebRequest 'https://github.com/brunomikoski/marbles-releases/releases/latest/download/Marbles-win-Setup.exe' -OutFile $setup -UseBasicParsing
    } catch {
        Write-Host "Couldn't download Marbles. Check your internet connection, or look for a release at https://github.com/brunomikoski/marbles/releases"
        return
    }
    Write-Host 'Installing Marbles...'
    try {
        (Start-Process $setup -PassThru).WaitForExit()
    } catch {
        Remove-Item $setup -ErrorAction SilentlyContinue
        Write-Host "Windows stopped the Marbles installer: $($_.Exception.Message)"
        Write-Host 'Report it with this message at https://github.com/brunomikoski/marbles/issues'
        return
    }
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (Test-Path $cli) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
    }
    Remove-Item $setup -ErrorAction SilentlyContinue
    if (-not (Test-Path $cli)) {
        Write-Host "Marbles didn't finish installing. Paste this line again, or ask for help at https://github.com/brunomikoski/marbles/issues"
        return
    }
    $code = Test-Path (Join-Path $env:USERPROFILE '.claude')
    $desktop = Test-Path (Join-Path $env:APPDATA 'Claude')
    if ($code -or $desktop) {
        Write-Host 'Connecting Claude...'
        & $cli setup
    }
    Write-Host ''
    Write-Host 'Marbles is installed. Your marbles appear on the taskbar.'
    Write-Host 'Getting started: {{origin}}/guide'
}
