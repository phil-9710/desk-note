#!/usr/bin/env bash
# Exercises the skill without a mailbox. A fake curl records the call.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCRIPT="${ROOT}/add-to-widget"
SECRET="SUPERSECRETKEY123456"
WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

export PATH="${WORKDIR}:${PATH}"
export DESKLIST_API_URL="http://127.0.0.1:8787"
export DESKLIST_BOT_KEY="$SECRET"
export DESKLIST_BOT_NAME="yello"
export DESKLIST_DAY="2026-12-03"
unset CURL_BODY CURL_FAIL CURL_STDERR CURL_CAPTURE

cat > "${WORKDIR}/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
out=""
data=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    -w) shift 2 ;;
    -X|-H) shift 2 ;;
    --data-binary) data="$2"; shift 2 ;;
    -sS) shift ;;
    *) shift ;;
  esac
done
printf '%s\n' "$data" > "${CURL_CAPTURE}"
if [[ "${CURL_STDERR:-}" == "leak" ]]; then
  printf 'verbose Authorization: Bearer %s\n' "$DESKLIST_BOT_KEY" >&2
fi
if [[ "${CURL_FAIL:-}" == "1" ]]; then
  exit 7
fi
if [[ -n "${CURL_BODY:-}" ]]; then
  printf '%s' "$CURL_BODY" > "$out"
else
  printf '%s' '{"item":{"id":"item-1","title":"Pay rent"},"duplicate":false}' > "$out"
fi
printf '200'
EOF
chmod +x "${WORKDIR}/curl" "$SCRIPT"

capture() {
  local name="$1"
  shift
  CURL_CAPTURE="${WORKDIR}/${name}.req" \
    CURL_STDERR="${CURL_STDERR:-}" \
    CURL_FAIL="${CURL_FAIL:-}" \
    CURL_BODY="${CURL_BODY:-}" \
    "$@" >"${WORKDIR}/${name}.out" 2>"${WORKDIR}/${name}.err" || echo "$?" >"${WORKDIR}/${name}.code"
}

assert_absent() {
  local file="$1"
  if grep -F "$SECRET" "$file" >/dev/null; then
    echo "secret leaked in $file" >&2
    cat "$file" >&2
    exit 1
  fi
}

# Refuse before any HTTP call.
if "$SCRIPT" add --title "Pay rent" >"${WORKDIR}/no-asked.out" 2>"${WORKDIR}/no-asked.err"; then
  echo "add without --asked should fail" >&2
  exit 1
fi
if [[ -e "${WORKDIR}/no-asked.req" ]]; then
  echo "curl was invoked without --asked" >&2
  exit 1
fi
grep -F "refusing to call the API" "${WORKDIR}/no-asked.err" >/dev/null

# Dry-run is stable and does not call curl.
"$SCRIPT" add --title "Pay Rent" --asked "add this to the widget" --dry-run >"${WORKDIR}/dry.out"
python3 - <<PY
import json
body = json.load(open("${WORKDIR}/dry.out"))
assert body["requested_by"] == "Bro"
assert body["asked_in_chat"] == "add this to the widget"
assert body["title"] == "Pay Rent"
expected = open("/dev/stdin").read().strip() if False else None
PY
expected="$(python3 "$ROOT/desklist_json.py" idemp yello "Pay Rent" "add this to the widget" 2026-12-03)"
python3 - "$expected" <<PY
import json, sys
body = json.load(open("${WORKDIR}/dry.out"))
assert body["idempotency_key"] == sys.argv[1], body["idempotency_key"]
assert "SUPERSECRETKEY123456" not in open("${WORKDIR}/dry.out").read()
PY

# Live add reports the id and does not print the token.
capture live "$SCRIPT" add --title "Pay rent" --asked "Bro said add rent to the widget"
grep -F "created item-1 Pay rent" "${WORKDIR}/live.out" >/dev/null
assert_absent "${WORKDIR}/live.out"
assert_absent "${WORKDIR}/live.err"
python3 - <<PY
import json
body = json.load(open("${WORKDIR}/live.req"))
assert body["requested_by"] == "Bro"
assert body["asked_in_chat"] == "Bro said add rent to the widget"
PY

# Curl's own stderr is redacted.
CURL_STDERR=leak capture leaky "$SCRIPT" add --title "Pay rent" --asked "add this to the widget"
assert_absent "${WORKDIR}/leaky.err"
grep -F "[redacted]" "${WORKDIR}/leaky.err" >/dev/null

# A failed curl does not dump the token.
CURL_FAIL=1 capture broken "$SCRIPT" add --title "Pay rent" --asked "add this to the widget" || true
assert_absent "${WORKDIR}/broken.out"
assert_absent "${WORKDIR}/broken.err"
grep -F "request failed" "${WORKDIR}/broken.err" >/dev/null

# Batch refuses a missing ask and, when valid, reports ids.
cat > "${WORKDIR}/bad.json" <<'EOF'
{"items":[{"title":"One","asked_in_chat":"compile my list into the widget"},{"title":"Two"}]}
EOF
if "$SCRIPT" add-batch "${WORKDIR}/bad.json" >"${WORKDIR}/bad.out" 2>"${WORKDIR}/bad.err"; then
  echo "bad batch should fail" >&2
  exit 1
fi
grep -F "asked_in_chat" "${WORKDIR}/bad.err" >/dev/null

cat > "${WORKDIR}/good.json" <<'EOF'
{"items":[
  {"title":"Pay the water bill","asked_in_chat":"compile my list into the widget","priority":"high"},
  {"title":"Reply to the tenant","asked_in_chat":"compile my list into the widget"}
]}
EOF
CURL_BODY='{"results":[{"status":"created","item":{"id":"a","title":"Pay the water bill"}},{"status":"duplicate","item":{"id":"b","title":"Reply to the tenant"}}]}' \
  capture batch "$SCRIPT" add-batch "${WORKDIR}/good.json"
grep -F "created a Pay the water bill" "${WORKDIR}/batch.out" >/dev/null
grep -F "duplicate b Reply to the tenant" "${WORKDIR}/batch.out" >/dev/null
grep -F "Added 1, duplicates 1, errors 0" "${WORKDIR}/batch.out" >/dev/null
assert_absent "${WORKDIR}/batch.out"
assert_absent "${WORKDIR}/batch.err"
python3 - <<PY
import json
body = json.load(open("${WORKDIR}/batch.req"))
assert len(body["items"]) == 2
assert all(item["requested_by"] == "Bro" and item["idempotency_key"] for item in body["items"])
assert "source_bot" not in body["items"][0]
PY

echo "skill tests passed"
