param(
    [Parameter(Position = 0)]
    [string]$Email,
    [int]$Days,
    [switch]$Lifetime,
    [switch]$Remove,
    [switch]$List,
    [switch]$Waitlist,
    [switch]$Local
)

$ErrorActionPreference = 'Stop'

function ConvertTo-Base64Url([byte[]]$Bytes) {
    [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

$target = '--remote'
$api = 'https://marbles.bar'
if ($Local) {
    $target = '--local'
    $api = 'http://127.0.0.1:8787'
}
$link = $null
$json = $false

if ($List) {
    $sql = "select invites.email, case when invites.access_until is null then 'for life' else date(invites.access_until, 'unixepoch') end as access, count(devices.id) as devices, max(devices.seen_at) as last_seen from invites left join devices on devices.email = invites.email group by invites.email order by invites.email;"
} elseif ($Waitlist) {
    $sql = "select waitlist.email, datetime(waitlist.added_at, 'unixepoch') as asked_at, invites.email is not null as invited from waitlist left join invites on invites.email = waitlist.email order by waitlist.added_at;"
} else {
    $address = "$Email".Trim().ToLowerInvariant()
    if ($address -notmatch "^[^@\s',;]+@[^@\s',;]+\.[^@\s',;]+$") {
        throw "Give an email address, for example: ./invite.ps1 name@gmail.com"
    }
    if ($Remove) {
        $sql = "delete from devices where email = '$address'; delete from checkins where email = '$address'; delete from sessions where email = '$address'; delete from codes where email = '$address'; delete from invites where email = '$address'; delete from waitlist where email = '$address';"
    } else {
        $bytes = [byte[]]::new(32)
        [Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
        $token = ConvertTo-Base64Url $bytes
        $hash = ConvertTo-Base64Url ([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($token)))
        $expires = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 7 * 24 * 3600
        $access = ''
        if ($PSBoundParameters.ContainsKey('Days')) {
            if ($Days -lt 1) {
                throw 'Give -Days a number of days, 1 or more, for example: -Days 365'
            }
            if ($Lifetime) {
                throw 'Give -Days or -Lifetime, not both.'
            }
            $access = "update invites set access_until = unixepoch() + $($Days * 86400) where email = '$address';"
        }
        if ($Lifetime) {
            $access = "update invites set access_until = null where email = '$address';"
        }
        $sql = "insert or ignore into invites (email) values ('$address'); $access delete from codes where expires_at < unixepoch(); insert into codes (hash, kind, email, expires_at) values ('$hash', 'setup', '$address', $expires); select case when access_until is null then 'for life' else 'until ' || date(access_until, 'unixepoch') end as access from invites where email = '$address';"
        $link = "$api/password/$token"
        $json = $true
    }
}

Push-Location $PSScriptRoot
try {
    if ($json) {
        $out = npx wrangler d1 execute marbles $target --json --command $sql
    } else {
        npx wrangler d1 execute marbles $target --command $sql
    }
    if ($LASTEXITCODE -ne 0) {
        $out
        throw "wrangler failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

if ($link) {
    $granted = (($out -join "`n") | ConvertFrom-Json)[-1].results[0].access
    Write-Host ''
    Write-Host "Invited $address, with access $granted."
    Write-Host ''
    Write-Host "Send them this link to set a password for email sign-in. It works once, for 7 days:"
    Write-Host $link
    Write-Host ''
    Write-Host 'And the getting-started page, which walks through install, sign-in and asking Claude for a marble:'
    Write-Host "$api/guide"
}
