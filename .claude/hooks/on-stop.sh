#!/usr/bin/env bash
# Stop hook: in cloud sessions, keep Claude working while scripts/check.sh fails.
# Local sessions are skipped; run the script by hand there.
[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || exit 0
cd "${CLAUDE_PROJECT_DIR:-}" || exit 2

if bash scripts/check.sh > /tmp/check.log 2>&1 < /dev/null; then
  rm -f /tmp/check.tries
  exit 0
fi

# Block at most 3 times in a row, so an unfixable failure cannot loop forever.
tries=$(( $(cat /tmp/check.tries 2>/dev/null || echo 0) + 1 ))
if [ "$tries" -gt 3 ]; then
  rm -f /tmp/check.tries
  echo "Checks still failing after 3 attempts; allowing stop" >&2
  exit 0
fi
echo "$tries" > /tmp/check.tries

{
  tail -n 80 /tmp/check.log | tail -c 8000
  echo "Checks failed"
} >&2
exit 2
