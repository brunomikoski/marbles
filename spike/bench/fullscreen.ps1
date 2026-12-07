param([string]$Title = 'Marbles bench fullscreen', [switch]$Secondary)

Add-Type -Namespace Bench -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(System.IntPtr context);'
[Bench.Dpi]::SetProcessDpiAwarenessContext([IntPtr]::new(-4)) | Out-Null
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Path (Join-Path $PSScriptRoot 'Probe.cs')

$screen = [System.Windows.Forms.Screen]::PrimaryScreen
if ($Secondary) {
    $screen = [System.Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary } | Select-Object -First 1
}
$form = [System.Windows.Forms.Form]::new()
$form.Text = $Title
$form.FormBorderStyle = 'None'
$form.StartPosition = 'Manual'
$form.AutoScaleMode = 'None'
$form.Bounds = $screen.Bounds
$form.TopMost = $true
$form.BackColor = [System.Drawing.Color]::FromArgb(16, 16, 16)
$label = [System.Windows.Forms.Label]::new()
$label.Text = 'Marbles benchmark: a stand-in fullscreen app. It closes by itself.'
$label.ForeColor = [System.Drawing.Color]::Gray
$label.AutoSize = $true
$label.Location = [System.Drawing.Point]::new(40, 40)
$form.Controls.Add($label)
$form.Add_Shown({ [Probe]::Front($form.Handle) })
[System.Windows.Forms.Application]::Run($form)
