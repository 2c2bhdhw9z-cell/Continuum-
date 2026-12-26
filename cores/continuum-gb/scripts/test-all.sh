#!/usr/bin/env bash
# Every cBoy test: the ROMs fetched, the whole test suite, then the one test that needs a feature
# of its own (SingleStepTests' ARM7TDMI set, tests/sst.rs). Ends with what passed, failed and was
# skipped.
#
#   scripts/test-all.sh                 a missing ROM is a failure
#   scripts/test-all.sh --allow-skips   a missing ROM is reported and the run goes on (the app's
#                                       build uses this: a download host being down must not stop it)
set -uo pipefail
cd "$(dirname "$0")/.."
[ "${1:-}" = --allow-skips ] && export CBOY_ALLOW_SKIPS=1
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

scripts/fetch-test-roms.sh || echo "some test ROMs could not be downloaded"
status=0
cargo test --release --no-fail-fast 2>&1 | tee "$log" || status=1
# The Color start-up file test needs files of your own, so it stays ignored without them.
if [ -n "${CBOY_CGB_BOOT:-}" ] && [ -n "${CBOY_AGB_BOOT:-}" ]; then
  cargo test --release --test roms a_colour_start_up_file -- --ignored 2>&1 | tee -a "$log" || status=1
fi
cargo test --release --features bus_script --test sst 2>&1 | tee -a "$log" || status=1

echo
echo "=== cBoy tests ==="
grep '^test result:' "$log" | awk '{ p += $4; f += $6 } END { print p " passed, " f " failed" }'
grep -E '^test .* ignored' "$log" | grep -v 'a tool, not a test\|bus_script' | sort -u
grep -aE '^error' "$log" | sort -u
grep -E '^test .* FAILED$' "$log" | sort -u
# The line a skipping test prints itself (tests/common/mod.rs), not the text of a failure.
skips="$(grep -aoE 'SKIPPED [a-z0-9_:]+: .*' "$log" | sort -u)"
if [ -n "$skips" ]; then
  echo "$(echo "$skips" | wc -l) SKIPPED (counted as passed above, and not run):"
  echo "$skips"
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "$skips" | sed 's/^/::warning title=cBoy test not run::/'; fi
fi
exit $status
