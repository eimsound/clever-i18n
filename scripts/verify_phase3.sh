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

step "Phase 3 Gate 0/9: Run full Phase 1 + Phase 2 verification suite"
"$SCRIPT_DIR/verify_phase2.sh"

step "Phase 3 Gate 1/9: clever check, fmt --check, lock & test-pkg on runtime/src/format.clvr and compiler/"
clever check runtime/src/format.clvr
clever fmt --check runtime/src/format.clvr runtime/tests/format_test.clvr
clever check compiler/src/api.clvr
clever fmt --check compiler/src/*.clvr compiler/tests/*.clvr
clever lock compiler
clever test-pkg compiler

step "Phase 3 Gate 2/9: CLI check on examples/l3_formatting"
cargo run --quiet -p clever-i18n-cli -- check -c examples/l3_formatting/clever-i18n.toml

step "Phase 3 Gate 3/9: CLI gen --check (drift detection) on examples/l3_formatting"
cargo run --quiet -p clever-i18n-cli -- gen --check -c examples/l3_formatting/clever-i18n.toml

step "Phase 3 Gate 4/9: clever check on examples/l3_formatting/src/i18n.clvr"
clever check examples/l3_formatting/src/i18n.clvr

step "Phase 3 Gate 5/9: clever fmt --check on examples/l3_formatting .clvr files"
clever fmt --check \
  examples/l3_formatting/src/i18n.clvr \
  examples/l3_formatting/tests/l3_e2e_test.clvr

step "Phase 3 Gate 6/9: clever lock verification on examples/l3_formatting"
clever lock examples/l3_formatting

step "Phase 3 Gate 7/9: clever test-pkg on examples/l3_formatting"
clever test-pkg examples/l3_formatting

step "Phase 3 Gate 8/9: Strict clever prove verification across all 4 core runtime modules"
admit_status=0
rg -n '\b(sorry|admit|axiom)\b' runtime/src/*.clvr || admit_status=$?
if [ "$admit_status" -eq 0 ]; then
  echo "FAIL: forbidden proof bypass token (sorry/admit/axiom) found in runtime/src/*.clvr" >&2
  exit 1
elif [ "$admit_status" -ne 1 ]; then
  echo "FAIL: rg exited with unexpected status $admit_status while scanning runtime/src/*.clvr" >&2
  exit "$admit_status"
fi
echo "ok: zero sorry/admit/axiom tokens in runtime/src/*.clvr"

TOTAL_USER_PROVEN=0

verify_prove_module() {
  local file="$1"
  local unproven_policy="$2"
  local min_proven="$3"
  shift 3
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

  if printf '%s\n' "$output" | rg -iq '^\s*failed\b'; then
    echo "FAIL: failed proof verdict(s) detected in $file" >&2
    exit 1
  fi

  local unproven_lines
  unproven_lines="$(printf '%s\n' "$output" | rg -i '^\s*unproven\b' || true)"
  if [ -n "$unproven_lines" ]; then
    local unexpected_unproven=""
    case "$unproven_policy" in
      none)
        unexpected_unproven="$unproven_lines"
        ;;
      eq)
        unexpected_unproven="$(printf '%s\n' "$unproven_lines" | rg -v '^\s*unproven[[:space:]]+Eq\.[A-Za-z0-9_]+<[^>]+>[[:space:]]*$' || true)"
        ;;
      eq_ord)
        unexpected_unproven="$(printf '%s\n' "$unproven_lines" | rg -v '^\s*unproven[[:space:]]+(Eq|Ord)\.[A-Za-z0-9_]+<[^>]+>[[:space:]]*$' || true)"
        ;;
      *)
        echo "FAIL: unknown unproven policy '$unproven_policy'" >&2
        exit 1
        ;;
    esac
    if [ -n "$unexpected_unproven" ]; then
      echo "FAIL: unexpected unproven obligation(s) in $file:" >&2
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

  local extra_count=0
  if [ "${#extra_items[@]}" -gt 0 ]; then
    for item in "${extra_items[@]}"; do
      [ -z "$item" ] && continue
      extra_count=$((extra_count + 1))
      local escaped_item
      escaped_item="$(printf '%s' "$item" | sed 's/[.[\*^$()+?{|]/\\&/g')"
      if ! printf '%s\n' "$output" | rg -q "^proven([[:space:]]+\(clever kernel\))?[[:space:]]+${escaped_item}([[:space:]]|$)"; then
        echo "FAIL: required obligation '$item' in $file was not reported as proven" >&2
        exit 1
      fi
    done
  fi

  local module_total=$((law_count + extra_count))
  if [ "$module_total" -lt "$min_proven" ]; then
    echo "FAIL: $file proven user obligations ($module_total) below baseline ($min_proven)" >&2
    exit 1
  fi
  TOTAL_USER_PROVEN=$((TOTAL_USER_PROVEN + module_total))
  echo "  ok: $file ($law_count user laws + $extra_count extra obligation(s) = $module_total proven, baseline >= $min_proven)"
}

verify_prove_module runtime/src/locale.clvr eq 20 matchLocale.ensures.0
verify_prove_module runtime/src/plural.clvr none 19
verify_prove_module runtime/src/bidi.clvr eq 12
verify_prove_module runtime/src/format.clvr eq_ord 20

if [ "$TOTAL_USER_PROVEN" -lt 71 ]; then
  echo "FAIL: total proven user obligations ($TOTAL_USER_PROVEN) below baseline (71)" >&2
  exit 1
fi
echo "ok: all 4 core runtime modules strictly proven ($TOTAL_USER_PROVEN user obligations >= 71)"

step "Phase 3 Gate 9/9: Zero UI/GUI-framework coupling check"
forbidden_token="cu""ju"
rg_status=0
rg -i "$forbidden_token" -g '!verify_phase1.sh' runtime/ compiler/ crates/ examples/ fixtures/ scripts/ Cargo.toml README.md || rg_status=$?
if [ "$rg_status" -eq 0 ]; then
  echo "FAIL: forbidden UI/GUI-framework reference found" >&2
  exit 1
elif [ "$rg_status" -ne 1 ]; then
  echo "FAIL: rg exited with unexpected status $rg_status" >&2
  exit "$rg_status"
fi
echo "ok: zero UI/GUI-framework references"

echo ""
echo "Phase 3 verification PASSED."
