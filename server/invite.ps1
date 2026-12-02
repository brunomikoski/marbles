param(
    [Parameter(Position = 0)]
    [string]$Email,
    [switch]$Remove,
    [switch]$List,
    [switch]$Local
)

$ErrorActionPreference = 'Stop'

$target = '--remote'
if ($Local) {
    $target = '--local'
}

if ($List) {
    $sql = 'select invites.email, count(devices.id) as devices, max(devices.seen_at) as last_seen from invites left join devices on devices.email = invites.email group by invites.email order by invites.email;'
} else {
    $address = "$Email".Trim().ToLowerInvariant()
    if ($address -notmatch "^[^@\s',;]+@[^@\s',;]+\.[^@\s',;]+$") {
        throw "Give an email address, for example: ./invite.ps1 name@gmail.com"
    }
    if ($Remove) {
        $sql = "delete from devices where email = '$address'; delete from invites where email = '$address';"
    } else {
        $sql = "insert or ignore into invites (email) values ('$address');"
    }
}

Push-Location $PSScriptRoot
try {
    npx wrangler d1 execute marbles $target --command $sql
    if ($LASTEXITCODE -ne 0) {
        throw "wrangler failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}
