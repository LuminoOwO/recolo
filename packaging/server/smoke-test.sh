#!/usr/bin/env bash
# Checks a running recolo-server over HTTP:  packaging/server/smoke-test.sh <base URL> <device token>
# Used by CI against the container; works against any server.
set -euo pipefail
base=${1:?base URL, e.g. http://127.0.0.1:8787}
token=${2:?a device token (recolo-server token add <name>)}
auth=(-H "Authorization: Bearer $token")
fail() { echo "FAIL: $*" >&2; exit 1; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
id="smoke-$RANDOM$RANDOM"
now=$(($(date +%s) * 1000))

curl -sf "$base/api/ping" | grep -q '"app":"recolo-server"' || fail "ping"
[ "$(code "$base/api/boards")" = 401 ] || fail "boards without a token should be 401"
[ "$(code "${auth[@]}" "$base/api/boards")" = 200 ] || fail "boards with the token"
board='{"format":1,"id":"'$id'","name":"Smoke test","rev":1,"created":'$now',"updated":'$now',"pins":[{"id":"p1aaa","kind":"note","x":0,"y":0,"w":220,"text":"hello from the smoke test","created":'$now',"updated":'$now'}],"edges":[],"next":2}'
curl -sf "${auth[@]}" -H 'Content-Type: application/json' -d "$board" "$base/api/boards/$id/sync" | grep -q 'hello from the smoke test' || fail "sync"
curl -sf "${auth[@]}" "$base/api/boards/$id" | grep -q 'hello from the smoke test' || fail "read back"
printf '\x89PNG\r\n\x1a\nsmoke' > /tmp/pb-smoke.png
[ "$(code "${auth[@]}" -X PUT --data-binary @/tmp/pb-smoke.png "$base/api/boards/$id/assets/smoke.png")" = 201 ] || fail "picture upload"
cmp -s /tmp/pb-smoke.png <(curl -sf "${auth[@]}" "$base/api/boards/$id/assets/smoke.png") || fail "picture download"
[ "$(code "${auth[@]}" -X DELETE "$base/api/boards/$id")" = 200 ] || fail "delete"
[ "$(code "${auth[@]}" -H 'Content-Type: application/json' -d "$board" "$base/api/boards/$id/sync")" = 410 ] || fail "an old copy must not bring a deleted board back"
curl -sf "$base/" | grep -qi '<html' || fail "web page"
echo "smoke test passed: $base"
