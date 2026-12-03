& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $setup = Join-Path $env:TEMP 'Marbles-win-Setup.exe'
    $cli = Join-Path $env:LOCALAPPDATA 'Marbles\current\marbles-cli.exe'
    Write-Host 'Downloading the latest Marbles...'
    try {
        Invoke-WebRequest 'https://github.com/brunomikoski/marbles-releases/releases/latest/download/Marbles-win-Setup.exe' -OutFile $setup -UseBasicParsing
    } catch {
        Write-Host "Couldn't download Marbles. Check your internet connection, or ask the person who invited you whether a release is out yet."
        return
    }
    Write-Host 'Installing Marbles...'
    (Start-Process $setup -PassThru).WaitForExit()
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (Test-Path $cli) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
    }
    Remove-Item $setup -ErrorAction SilentlyContinue
    if (-not (Test-Path $cli)) {
        Write-Host "Marbles didn't finish installing. Paste this line again, or reply to your invite for help."
        return
    }
    Write-Host 'Connecting your AI tools...'
    & $cli setup
    Write-Host ''
    Write-Host 'Marbles is installed. Click "Sign in to Marbles" on your taskbar to start.'
    Write-Host 'Getting started: {{origin}}/guide'
}
