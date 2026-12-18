param(
    [switch] $Check
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$out = Join-Path $root 'THIRD-PARTY-LICENSES.txt'
$rule = '-' * 78

$json = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'spike/Cargo.toml')
if ($LASTEXITCODE -ne 0) {
    throw 'cargo metadata failed.'
}
$meta = ($json -join "`n") | ConvertFrom-Json -AsHashtable

$packages = @{}
foreach ($package in $meta.packages) {
    $packages[$package.id] = $package
}
$nodes = @{}
foreach ($node in $meta.resolve.nodes) {
    $nodes[$node.id] = $node
}

$shipped = [System.Collections.Generic.HashSet[string]]::new()
$queue = [System.Collections.Generic.Stack[string]]::new()
$queue.Push($meta.resolve.root)
while ($queue.Count -gt 0) {
    $id = $queue.Pop()
    if (-not $shipped.Add($id)) {
        continue
    }
    foreach ($dep in $nodes[$id].deps) {
        if (@($dep.dep_kinds | Where-Object { $null -eq $_.kind }).Count -eq 0) {
            continue
        }
        $queue.Push($dep.pkg)
    }
}
$shipped.Remove($meta.resolve.root) | Out-Null

$byLabel = @{}
foreach ($id in $shipped) {
    $package = $packages[$id]
    $label = '{0} {1}' -f $package.name, $package.version
    $byLabel[$label] = [pscustomobject]@{
        Name = $package.name
        Label = $label
        License = $package.license
        Repository = $package.repository
        Folder = Split-Path -Parent $package.manifest_path
    }
}
$labels = [string[]]@($byLabel.Keys)
[Array]::Sort($labels, [StringComparer]::Ordinal)
$crates = @($labels | ForEach-Object { $byLabel[$_] })

$texts = [ordered]@{}
$bare = [System.Collections.Generic.List[object]]::new()
foreach ($crate in $crates) {
    $files = [string[]]@(Get-ChildItem -LiteralPath $crate.Folder -File |
        Where-Object { $_.Name -match '^(licen[cs]e|copying|unlicense|notice|copyright)' } |
        ForEach-Object { $_.FullName })
    $kept = Join-Path $PSScriptRoot ('third-party/{0}.txt' -f $crate.Name)
    if ($files.Count -eq 0 -and (Test-Path -LiteralPath $kept)) {
        $files = [string[]]@($kept)
    }
    if ($files.Count -eq 0) {
        $bare.Add($crate)
        continue
    }
    [Array]::Sort($files, [StringComparer]::OrdinalIgnoreCase)
    foreach ($file in $files) {
        $lines = [IO.File]::ReadAllText($file, [Text.Encoding]::UTF8) -replace "`r`n?", "`n" -split "`n"
        $text = (($lines | ForEach-Object { $_.TrimEnd() }) -join "`n").Trim("`n")
        if (-not $text) {
            continue
        }
        if (-not $texts.Contains($text)) {
            $texts[$text] = [System.Collections.Generic.List[string]]::new()
        }
        $texts[$text].Add($crate.Label)
    }
}

$page = [System.Collections.Generic.List[string]]::new()
$page.Add('Third-party licences')
$page.Add('')
$page.Add('Marbles is under the MIT licence: see LICENSE. It is built from the open source')
$page.Add('Rust crates listed here, and this file carries their licence texts.')
$page.Add('Its installer and updater are Velopack, which is in the list.')
$page.Add('')
$page.Add('Claude, Codex, Antigravity, Windows and other names and logos belong to their')
$page.Add('owners, and Marbles is not affiliated with them.')
$page.Add('')
$page.Add('This file is written by .github/scripts/third-party.ps1 from spike/Cargo.lock.')
$page.Add('Do not edit it by hand.')
$page.Add('')
$page.Add($rule)
$page.Add(('The {0} crates in Marbles' -f $crates.Count))
$page.Add($rule)
$page.Add('')
foreach ($crate in $crates) {
    $page.Add(('{0}  ({1})' -f $crate.Label, $crate.License))
    $page.Add(('    {0}' -f $crate.Repository))
}
if ($bare.Count -gt 0) {
    $page.Add('')
    $page.Add($rule)
    $page.Add('Crates whose package ships no licence file')
    $page.Add($rule)
    $page.Add('')
    $page.Add('Their licence is the one named beside them, and its text is at their address.')
    $page.Add('')
    foreach ($crate in $bare) {
        $page.Add(('{0}  ({1})' -f $crate.Label, $crate.License))
        $page.Add(('    {0}' -f $crate.Repository))
    }
}
foreach ($text in $texts.Keys) {
    $page.Add('')
    $page.Add($rule)
    $page.Add('Licence text for:')
    foreach ($label in $texts[$text]) {
        $page.Add(('    {0}' -f $label))
    }
    $page.Add($rule)
    $page.Add('')
    $page.Add($text)
}
$fresh = ($page -join "`n") + "`n"

if (-not $Check) {
    [IO.File]::WriteAllText($out, $fresh, [Text.UTF8Encoding]::new($false))
    Write-Output ('Wrote {0}: {1} crates, {2} licence texts, {3} without a licence file.' -f $out, $crates.Count, $texts.Count, $bare.Count)
    return
}

$current = if (Test-Path -LiteralPath $out) { [IO.File]::ReadAllText($out, [Text.Encoding]::UTF8) -replace "`r`n", "`n" } else { '' }
if ($current -cne $fresh) {
    throw 'THIRD-PARTY-LICENSES.txt is out of date. Run pwsh .github/scripts/third-party.ps1 and commit the result.'
}
Write-Output ('THIRD-PARTY-LICENSES.txt matches spike/Cargo.lock: {0} crates.' -f $crates.Count)
