param([int]$Port = 47821, [string]$AskBefore = '')

$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.Encoding]::UTF8
$hook = [Console]::In.ReadToEnd() | ConvertFrom-Json

$event = [ordered]@{ tool = 'Claude Code'; app = 'claude.exe'; session = $hook.session_id }
if ($hook.cwd) { $event.cwd = $hook.cwd }
$held = ''

function Ask-Card($name) {
    $event.state = 'waiting'
    $event.question = "Allow $($hook.tool_name)?"
    if ($hook.tool_input.command) { $event.code = $hook.tool_input.command }
    $event.options = @('Allow', 'Deny')
    $event.hold = $true
    $script:held = $name
}

switch ($hook.hook_event_name) {
    'UserPromptSubmit' { $event.state = 'working' }
    'PreToolUse' {
        $event.state = 'working'
        $used = $hook.tool_input
        switch ($hook.tool_name) {
            'Bash' { $event.step = "Running $(($used.command -split "`n")[0])" }
            'Read' { $event.step = "Reading $(Split-Path $used.file_path -Leaf)" }
            'Edit' { $event.step = "Editing $(Split-Path $used.file_path -Leaf)" }
            'Write' { $event.step = "Writing $(Split-Path $used.file_path -Leaf)" }
            default { $event.step = "Using $($hook.tool_name)" }
        }
        if ($AskBefore -and $hook.tool_name -eq $AskBefore) {
            $event.Remove('step')
            Ask-Card 'PreToolUse'
        }
    }
    'PostToolUse' {
        if ($hook.tool_name -ne 'TodoWrite') { exit 0 }
        $event.state = 'working'
        $event.plan = @($hook.tool_input.todos | ForEach-Object {
            $status = switch ($_.status) { 'in_progress' { 'working' } 'completed' { 'done' } default { 'pending' } }
            @{ text = $_.content; status = $status }
        })
    }
    'PermissionRequest' { Ask-Card 'PermissionRequest' }
    'Stop' {
        $event.state = 'done'
        if ($hook.last_assistant_message) { $event.message = $hook.last_assistant_message }
    }
    'StopFailure' {
        $event.state = 'failed'
        $event.error = "$($hook.error)"
    }
    default { exit 0 }
}

$body = [Text.Encoding]::UTF8.GetBytes(($event | ConvertTo-Json -Depth 6 -Compress))
$wait = 5
if ($held) { $wait = 600 }
try {
    $reply = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/agent/event" -Method Post -Body $body -ContentType 'application/json' -TimeoutSec $wait
} catch {
    exit 0
}

if (-not $held) { exit 0 }
if (-not $reply.answer) { exit 0 }
$allowed = $reply.answer -eq 'Allow'
if ($held -eq 'PreToolUse') {
    $decision = 'deny'
    if ($allowed) { $decision = 'allow' }
    @{ hookSpecificOutput = @{ hookEventName = 'PreToolUse'; permissionDecision = $decision; permissionDecisionReason = 'Answered on the Marbles card' } } | ConvertTo-Json -Depth 5 -Compress
    exit 0
}
$decision = @{ behavior = 'deny'; message = 'Denied from Marbles' }
if ($allowed) { $decision = @{ behavior = 'allow' } }
@{ hookSpecificOutput = @{ hookEventName = 'PermissionRequest'; decision = $decision } } | ConvertTo-Json -Depth 5 -Compress
