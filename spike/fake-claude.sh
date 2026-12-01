#!/usr/bin/env bash
# Usage: fake-claude.sh <step> [project] [cli|desktop|routine]   or   fake-claude.sh usage [percent]
step=$1
name=${2:-superlativos}
if [ "$step" = usage ]; then name=superlativos; fi
case "${3:-cli}" in
  desktop) query="entry=claude-desktop&host=local_fake-$name&attended=1" ;;
  routine) query="entry=claude-desktop&host=local_fake-$name&attended=0" ;;
  *) query="entry=cli&attended=1" ;;
esac
url=http://127.0.0.1:47821/claude
cwd="D:/Projects/Personal/$name"
sid="fake-$name"
now=$(date +%s)
post() { curl -s -m 2 --data-binary "$2" "$url/$1?$query"; echo " [curl $?]"; }
event() { post event "{\"hook_event_name\":\"$1\",\"session_id\":\"$sid\",\"cwd\":\"$cwd\"$2}"; }
case "$step" in
  usage) post status "{\"session_id\":\"$sid\",\"cwd\":\"$cwd\",\"model\":{\"display_name\":\"Opus 5.5\"},\"context_window\":{\"used_percentage\":41.4},\"rate_limits\":{\"five_hour\":{\"used_percentage\":${2:-62.3},\"resets_at\":$((now+7200))},\"seven_day\":{\"used_percentage\":41.2,\"resets_at\":$((now+400000))}}}" ;;
  prompt) event UserPromptSubmit ',"prompt":"x"' ;;
  ask) event PermissionRequest ',"tool_name":"Bash"' ;;
  answer) event PostToolUse ',"tool_name":"Bash","tool_use_id":"t1"' ;;
  stop) event Stop ',"stop_hook_active":false' ;;
  fail) event StopFailure ',"error":"server_error"' ;;
  limit) event StopFailure ',"error":"rate_limit"' ;;
  end) event SessionEnd ',"reason":"other"' ;;
esac
