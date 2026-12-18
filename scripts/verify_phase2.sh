#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

if ! command -v clever >/dev/null 2>&1; then
  if [ -x "${HOME}/.clever/bin/clever" ]; then
    export PATH="${HOME}/.clever/bin:${PATH}"
  elif [ -x "${HOME}/.local/bin/clever" ]; then
    export PATH="${HOME}/.local/bin:${PATH}"
  fi
fi

step() {
  echo ""
  echo "==> $1"
}

step "Phase 2 Gate 0/8: Run full Phase 1 verification suite"
"$SCRIPT_DIR/verify_phase1.sh"

step "Phase 2 Gate 1/8: Mozilla fluent-fixtures conformance & L2 semantic suite"
cargo test -p clever-i18n-core --test fluent_fixtures_conformance

step "Phase 2 Gate 2/8: CLI check on examples/l2_advanced"
cargo run --quiet -p clever-i18n-cli -- check -c examples/l2_advanced/clever-i18n.toml

step "Phase 2 Gate 3/8: CLI gen --check (drift detection) on examples/l2_advanced"
cargo run --quiet -p clever-i18n-cli -- gen --check -c examples/l2_advanced/clever-i18n.toml

step "Phase 2 Gate 4/8: clever check on examples/l2_advanced/src/i18n.clvr"
clever check examples/l2_advanced/src/i18n.clvr

step "Phase 2 Gate 5/8: clever fmt --check on examples/l2_advanced .clvr files"
clever fmt --check \
  examples/l2_advanced/src/i18n.clvr \
  examples/l2_advanced/tests/l2_e2e_test.clvr

step "Phase 2 Gate 6/8: clever lock verification on examples/l2_advanced"
clever lock examples/l2_advanced

step "Phase 2 Gate 7/8: clever test-pkg on examples/l2_advanced"
clever test-pkg examples/l2_advanced

step "Phase 2 Gate 8/8: Zero UI-framework coupling check"
forbidden_token="cu""ju"
rg_status=0
rg -i "$forbidden_token" -g '!verify_phase1.sh' runtime/ crates/ examples/ fixtures/ scripts/ Cargo.toml README.md || rg_status=$?
if [ "$rg_status" -eq 0 ]; then
  echo "FAIL: forbidden UI-framework reference found" >&2
  exit 1
elif [ "$rg_status" -ne 1 ]; then
  echo "FAIL: rg exited with unexpected status $rg_status" >&2
  exit "$rg_status"
fi
echo "ok: zero UI-framework references"

echo ""
echo "Phase 2 verification PASSED."
