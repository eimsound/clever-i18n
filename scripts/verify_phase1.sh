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

step "1/10 Rust clippy (--workspace --all-targets -- -D warnings)"
cargo clippy --workspace --all-targets -- -D warnings

step "2/10 Rust test (--workspace)"
cargo test --workspace

step "3/10 CLI check on examples/basic"
cargo run --quiet -p clever-i18n-cli -- check -c examples/basic/clever-i18n.toml

step "4/10 CLI gen --check (drift detection) on examples/basic"
cargo run --quiet -p clever-i18n-cli -- gen --check -c examples/basic/clever-i18n.toml

step "5/10 clever check on runtime and example modules"
for f in \
  runtime/src/locale.clvr \
  runtime/src/plural.clvr \
  runtime/src/bidi.clvr \
  examples/basic/src/i18n.clvr
do
  echo "  checking $f"
  clever check "$f"
done

step "6/10 clever fmt --check on all runtime and example .clvr files"
clever fmt --check \
  runtime/src/locale.clvr \
  runtime/src/plural.clvr \
  runtime/src/bidi.clvr \
  runtime/tests/*.clvr \
  examples/basic/src/i18n.clvr \
  examples/basic/tests/e2e_test.clvr

step "7/10 clever lock verification"
clever lock runtime
clever lock examples/basic

step "8/10 clever test-pkg (runtime + examples/basic)"
clever test-pkg runtime
clever test-pkg examples/basic

step "9/10 clever prove (--incremental) on core runtime modules"
sorry_status=0
rg -n '\bsorry\b' runtime/src/*.clvr || sorry_status=$?
if [ "$sorry_status" -eq 0 ]; then
  echo "FAIL: forbidden 'sorry' token found in runtime/src/*.clvr" >&2
  exit 1
elif [ "$sorry_status" -ne 1 ]; then
  echo "FAIL: rg exited with unexpected status $sorry_status while scanning for sorry" >&2
  exit "$sorry_status"
fi
echo "ok: zero 'sorry' tokens in runtime/src/*.clvr"

verify_prove_module() {
  local file="$1"
  local allow_derived_eq="$2"
  shift 2
  local -a extra_items=("$@")

  echo "  proving $file"
  local output
  local prove_status=0
  output="$(clever prove "$file" --incremental 2>&1)" || prove_status=$?
  printf '%s\n' "$output"
  if [ "$prove_status" -ne 0 ]; then
    echo "FAIL: clever prove exited with status $prove_status on $file" >&2
    exit "$prove_status"
  fi

  if printf '%s\n' "$output" | rg -q '^\s*failed\b'; then
    echo "FAIL: failed proof verdict(s) detected in $file" >&2
    exit 1
  fi

  local unproven_lines
  unproven_lines="$(printf '%s\n' "$output" | rg '^\s*unproven\b' || true)"
  if [ -n "$unproven_lines" ]; then
    if [ "$allow_derived_eq" != "yes" ]; then
      echo "FAIL: unexpected unproven law(s) in $file:" >&2
      printf '%s\n' "$unproven_lines" >&2
      exit 1
    fi
    local unexpected_unproven
    unexpected_unproven="$(printf '%s\n' "$unproven_lines" | rg -v '^\s*unproven[[:space:]]+Eq\.[A-Za-z0-9_]+<[^>]+>[[:space:]]*$' || true)"
    if [ -n "$unexpected_unproven" ]; then
      echo "FAIL: unexpected non-derived-Eq unproven law(s) in $file:" >&2
      printf '%s\n' "$unexpected_unproven" >&2
      exit 1
    fi
  fi

  local user_laws
  user_laws="$(rg --only-matching --no-filename --replace '$1' '^\s*law\s+([A-Za-z_][A-Za-z0-9_]*)' "$file" || true)"
  if [ -z "$user_laws" ]; then
    echo "FAIL: no user laws found in $file" >&2
    exit 1
  fi

  local law_count=0
  local item
  while IFS= read -r item; do
    [ -z "$item" ] && continue
    law_count=$((law_count + 1))
    if ! printf '%s\n' "$output" | rg -q "^proven([[:space:]]+\(clever kernel\))?[[:space:]]+${item}([[:space:]]|$)"; then
      echo "FAIL: user law '$item' in $file was not reported as proven" >&2
      exit 1
    fi
  done <<< "$user_laws"

  if [ "${#extra_items[@]}" -gt 0 ]; then
    for item in "${extra_items[@]}"; do
      [ -z "$item" ] && continue
      local escaped_item
      escaped_item="$(printf '%s' "$item" | sed 's/[.[\*^$()+?{|]/\\&/g')"
      if ! printf '%s\n' "$output" | rg -q "^proven([[:space:]]+\(clever kernel\))?[[:space:]]+${escaped_item}([[:space:]]|$)"; then
        echo "FAIL: required obligation '$item' in $file was not reported as proven" >&2
        exit 1
      fi
    done
  fi

  echo "  ok: $file ($law_count user laws + ${#extra_items[@]} extra obligation(s) proven)"
}

verify_prove_module runtime/src/plural.clvr no
verify_prove_module runtime/src/locale.clvr yes matchLocale.ensures.0
verify_prove_module runtime/src/bidi.clvr yes

step "10/10 Zero GUI-framework coupling check"
rg_status=0
rg -i "cuju" runtime/ crates/ examples/ fixtures/ Cargo.toml README.md || rg_status=$?
if [ "$rg_status" -eq 0 ]; then
  echo "FAIL: forbidden GUI-framework reference found" >&2
  exit 1
elif [ "$rg_status" -ne 1 ]; then
  echo "FAIL: rg exited with unexpected status $rg_status" >&2
  exit "$rg_status"
fi
echo "ok: zero GUI-framework references"

echo ""
echo "Phase 1 verification PASSED."
