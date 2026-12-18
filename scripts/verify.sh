#!/usr/bin/env bash
# Single-entry verification for clever-i18n, runnable locally and in CI from a clean checkout.
#
#   scripts/verify.sh               # every core step, in order, stopping at the first failure
#   scripts/verify.sh STEP...       # only these steps, in the order given
#   scripts/verify.sh --list        # print the steps
#
# Core steps (the default, in this order):
#   prereqs   tools and pinned Clever toolchain version (matching ./clever-toolchain)
#   fmt       clever fmt --check on every tracked .clvr file
#   check     clever check (bounded parallel) on .clvr files under runtime/, compiler/, examples/
#   clippy    cargo clippy --locked --workspace --all-targets -- -D warnings
#   test      cargo test --locked --workspace (core unit, fluent-fixtures, codegen, CLI integration)
#   examples  CLI check & gen --check drift detection, clever lock, and clever test-pkg across
#             runtime/, compiler/, and all examples
#   prove     zero sorry/admit/axiom check + strict clever prove (--incremental) across all 4 core
#             runtime modules (>= 71 proven user obligations)
#
# Environment:
#   CLEVER_I18N_VERIFY_JOBS          parallel clever check workers (default: min(nproc, 4))
#   CLEVER_I18N_VERIFY_LOG_DIR       parent directory for a unique verify-run.XXXXXX log subdirectory
#                                    (relative to the calling directory; default: a unique directory
#                                    under TMPDIR removed on success)
#   CLEVER_I18N_VERIFY_REQUIRE_LEAN  set to 1 to require Lean in `prereqs` even when `prove` is
#                                    not among the requested steps (used by CI)
#   CLEVER_I18N_TIMEOUT_<STEP>       per-command timeout in seconds, e.g. CLEVER_I18N_TIMEOUT_TEST=1800
#   CLEVER, CLEVER_BIN               explicit clever executable to use (checked against ./clever-toolchain)
#   CLEVER_LEAN                      explicit lean executable for `prove` (checked against Clever toolchain.toml)
set -euo pipefail

caller_dir=$PWD
repo_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
cd -- "$repo_root"

CORE_STEPS=(prereqs fmt check clippy test examples prove)
CHECK_ROOTS=(runtime compiler examples)
CLEVER_PACKAGES=(runtime compiler examples/basic examples/l2_advanced examples/l3_formatting)
EXAMPLE_PROJECTS=(examples/basic examples/l2_advanced examples/l3_formatting)

default_jobs=$(nproc 2>/dev/null || echo 1)
if [ "$default_jobs" -gt 4 ]; then default_jobs=4; fi
jobs=${CLEVER_I18N_VERIFY_JOBS:-$default_jobs}

die() { echo "verify: $*" >&2; exit 1; }
note() { echo "verify: $*"; }

# A positive integer without a leading zero: `xargs -P 00` means unlimited, `timeout 00` none.
positive() { case "$1" in '' | *[!0-9]* | 0*) return 1 ;; esac; }

positive "$jobs" || die "CLEVER_I18N_VERIFY_JOBS must be a positive integer (got '$jobs')"

step_timeout() {
  local name="CLEVER_I18N_TIMEOUT_${1^^}"
  local value=${!name:-$2}
  positive "$value" || die "$name must be a positive integer (got '$value')"
  echo "$value"
}

# Files with an extension under the given roots, NUL-separated: tracked plus untracked non-ignored
# files in a git checkout, or plain files outside build directories in an archive export.
list_files() {
  local extension=$1 root
  shift
  local pathspecs=()
  for root in "$@"; do pathspecs+=("$root/*.$extension"); done
  if [ "$(git rev-parse --show-toplevel 2>/dev/null)" = "$repo_root" ]; then
    git ls-files -z --cached --others --exclude-standard -- "${pathspecs[@]}" \
      | while IFS= read -r -d '' file; do
          if [ -f "$file" ]; then printf '%s\0' "$file"; fi
        done
  else
    find "$@" \( -name target -o -name .clever -o -name .clever-build -o -name out -o -name build \) -prune \
      -o -type f -name "*.$extension" -print0
  fi
}

lookup_clever() {
  local label=$1 found=$2
  if [[ $found != */* ]]; then
    found=$(cd -- "$caller_dir" && type -P -- "$found") \
      || { echo "verify: $label '$2' not found on PATH" >&2; return 1; }
  elif [[ $found != /* ]]; then
    found=$caller_dir/$found
  fi
  if [ ! -f "$found" ] || [ ! -x "$found" ]; then
    echo "verify: $label '$2' is not an executable file" >&2
    return 1
  fi
  realpath -e -- "$found"
}

# Resolve the clever toolchain shim (~/.clever/bin/clever) into the concrete toolchain binary it
# selects for this repository so temporary test packages in /tmp run the exact pinned version.
unwrap_clever() {
  local label=$1 candidate=$2 output lines directory target
  if ! output=$(cd -- "$repo_root" && timeout 60 "$candidate" toolchain show 2>/dev/null </dev/null); then
    if [[ ${output%%$'\n'*} == *"not installed"* ]]; then
      echo "verify: $label is the clever toolchain shim ($candidate); for $repo_root it says: ${output%%$'\n'*}" >&2
      return 1
    fi
    echo "$candidate"
    return 0
  fi
  lines=$(printf '%s\n' "$output" | wc -l)
  directory=${output#*$'\n'}
  if [ "$lines" -ne 2 ] || [[ ${output%%$'\n'*} != [0-9]*" ("*")" ]] || [[ $directory != /* ]]; then
    echo "verify: $label ($candidate): unexpected 'toolchain show' output from $repo_root:" >&2
    printf '%s\n' "$output" | sed 's/^/    /' >&2
    return 1
  fi
  target=$directory/bin/clever
  if [ ! -f "$target" ] || [ ! -x "$target" ]; then
    echo "verify: $label ($candidate) selects $directory, which has no executable bin/clever" >&2
    return 1
  fi
  target=$(realpath -e -- "$target") || return 1
  if (cd -- "$repo_root" && timeout 60 "$target" toolchain show) >/dev/null 2>&1 </dev/null; then
    echo "verify: $label ($candidate) selects $target, which is itself a toolchain shim" >&2
    return 1
  fi
  echo "$target"
}

resolve_clever() {
  local from_clever="" from_bin="" chosen wanted_version actual_version directory
  command -v timeout >/dev/null 2>&1 || die "missing GNU timeout"
  command -v realpath >/dev/null 2>&1 || die "missing realpath"

  if [ -n "${CLEVER:-}" ]; then
    from_clever=$(lookup_clever CLEVER "$CLEVER") || return 1
    from_clever=$(unwrap_clever CLEVER "$from_clever") || return 1
  fi
  if [ -n "${CLEVER_BIN:-}" ]; then
    from_bin=$(lookup_clever CLEVER_BIN "$CLEVER_BIN") || return 1
    from_bin=$(unwrap_clever CLEVER_BIN "$from_bin") || return 1
  fi
  if [ -n "$from_clever" ] && [ -n "$from_bin" ] && [ "$from_clever" != "$from_bin" ]; then
    die "CLEVER ($CLEVER) runs $from_clever but CLEVER_BIN ($CLEVER_BIN) runs $from_bin; unset one"
  fi
  chosen=${from_clever:-$from_bin}
  if [ -z "$chosen" ]; then
    if chosen=$(lookup_clever PATH clever 2>/dev/null); then
      chosen=$(unwrap_clever PATH "$chosen") || return 1
    elif [ -x "${HOME:-}/.clever/bin/clever" ]; then
      chosen=$(lookup_clever "default clever" "${HOME}/.clever/bin/clever") || return 1
      chosen=$(unwrap_clever "default clever" "$chosen") || return 1
    elif [ -x "${HOME:-}/.local/bin/clever" ]; then
      chosen=$(lookup_clever "local clever" "${HOME}/.local/bin/clever") || return 1
      chosen=$(unwrap_clever "local clever" "$chosen") || return 1
    else
      die "clever not found (install via scripts/install-clever.sh or add clever to PATH)"
    fi
  fi

  wanted_version=$(sed -e 's/#.*//' -e 's/[[:space:]]//g' "$repo_root/clever-toolchain" | grep -v '^$' | head -n 1)
  [[ "$wanted_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
    || die "clever-toolchain holds no valid version: '$wanted_version'"

  for directory in / "$repo_root"; do
    actual_version=$(cd -- "$directory" && timeout 60 "$chosen" --version) \
      || die "$chosen --version failed from $directory"
    case "$actual_version" in
      "clever $wanted_version "* | "clever $wanted_version") ;;
      *) die "expected clever $wanted_version (from clever-toolchain), got: $actual_version" ;;
    esac
  done

  echo "$chosen"
}

# Read the expected Lean version (e.g. `4.34.0`) from the resolved Clever toolchain's
# `toolchain.toml`, matching Clever/Toolchain.lean's discovery order:
#   1. CLEVER_LEAN
#   2. ${ELAN_HOME:-$HOME/.elan}/toolchains/leanprover--lean4---v<version>/bin/lean
#   3. `lean` on PATH
check_lean_prereq() {
  local toolchain_toml raw_version expected_lean="" lean_bin="" elan_candidate="" version_output=""
  toolchain_toml=$(dirname -- "$(dirname -- "$CLEVER")")/toolchain.toml
  if [ -f "$toolchain_toml" ]; then
    raw_version=$(sed -nE 's/^[[:space:]]*lean[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$toolchain_toml" | head -n 1)
    expected_lean=${raw_version#v}
  fi

  local install_hint="install via scripts/install-lean.sh, 'elan toolchain install leanprover/lean4:v${expected_lean:-4.34.0}', or set CLEVER_LEAN"

  if [ -n "${CLEVER_LEAN:-}" ]; then
    lean_bin=$(lookup_clever CLEVER_LEAN "$CLEVER_LEAN") || die "invalid CLEVER_LEAN ($install_hint)"
  else
    if [ -n "$expected_lean" ] && [ -n "${ELAN_HOME:-${HOME:-}}" ]; then
      elan_candidate=${ELAN_HOME:-$HOME/.elan}/toolchains/leanprover--lean4---v${expected_lean}/bin/lean
      if [ -x "$elan_candidate" ]; then
        lean_bin=$elan_candidate
      fi
    fi
    if [ -z "$lean_bin" ]; then
      lean_bin=$(type -P lean 2>/dev/null || true)
    fi
  fi

  if [ -z "$lean_bin" ]; then
    die "lean${expected_lean:+ v$expected_lean} is required for 'prove' ($install_hint)"
  fi

  if ! version_output=$(cd / && timeout 60 "$lean_bin" --version 2>&1 </dev/null); then
    die "lean ($lean_bin) failed '--version': ${version_output%%$'\n'*} ($install_hint)"
  fi

  if [ -n "$expected_lean" ]; then
    case "$version_output" in
      "Lean (version $expected_lean,"* | "Lean (version $expected_lean)"*) ;;
      *) die "expected Lean v$expected_lean (from $toolchain_toml), got: $version_output ($install_hint)" ;;
    esac
  fi

  note "lean: $lean_bin ($version_output)"
}

# ---- steps ---------------------------------------------------------------------------------

step_prereqs() {
  local missing=0
  need() {
    if ! command -v "$1" >/dev/null 2>&1; then
      echo "  missing: $1 ($2)" >&2
      missing=1
    fi
  }
  need timeout "GNU coreutils"
  need xargs "GNU findutils"
  need grep "POSIX/GNU grep"
  need awk "POSIX/GNU awk"
  need sed "POSIX/GNU sed"
  need cargo "Rust toolchain"
  need rustc "Rust toolchain"
  need cc "C compiler for build.rs and clever test-pkg"
  need ar "archiver for build.rs"
  [ "$missing" -eq 0 ] || die "missing prerequisites"

  cargo clippy --version >/dev/null 2>&1 \
    || die "cargo clippy is not installed (rustup component add clippy)"
  note "clever: $CLEVER ($("$CLEVER" --version)); bare \`clever\` on PATH: $(type -P clever)"
  note "$(rustc --version); $(cargo --version); $(cargo clippy --version)"
  if [ "$need_lean_in_prereqs" -eq 1 ]; then
    check_lean_prereq
  fi
  note "jobs: $jobs"
}

step_fmt() {
  local timeout_seconds count
  timeout_seconds=$(step_timeout fmt 300)
  count=$(list_files clvr "${CHECK_ROOTS[@]}" | tr -cd '\0' | wc -c)
  [ "$count" -gt 0 ] || die "no .clvr files found under ${CHECK_ROOTS[*]}"
  note "clever fmt --check on $count files (timeout=${timeout_seconds}s)"
  list_files clvr "${CHECK_ROOTS[@]}" | xargs -0 timeout --kill-after=30 "$timeout_seconds" "$CLEVER" fmt --check
}

step_check() {
  local timeout_seconds count failures check_logs
  timeout_seconds=$(step_timeout check 300)
  count=$(list_files clvr "${CHECK_ROOTS[@]}" | tr -cd '\0' | wc -c)
  [ "$count" -gt 0 ] || die "no .clvr files found under ${CHECK_ROOTS[*]}"
  note "clever check on $count files under ${CHECK_ROOTS[*]} (jobs=$jobs, timeout=${timeout_seconds}s each)"
  check_logs="$log_dir/check"
  rm -rf -- "${check_logs:?}"
  mkdir -p -- "$check_logs"
  # shellcheck disable=SC2016  # worker expands its own variables
  list_files clvr "${CHECK_ROOTS[@]}" \
    | CHECK_LOGS=$check_logs CHECK_TIMEOUT=$timeout_seconds xargs -0 -n 1 -P "$jobs" bash -c '
        log="$CHECK_LOGS/$(printf "%s" "$1" | tr "/" "_").log"
        if timeout --kill-after=30 "$CHECK_TIMEOUT" "$CLEVER" check "$1" >"$log" 2>&1; then
          exit 0
        else
          status=$?
          touch "$log.failed"
          { echo "FAIL (exit $status): clever check $1"; sed "s/^/    /" "$log"; } >&2
          exit 1
        fi' _ \
    || {
      failures=$(find "$check_logs" -name '*.failed' | wc -l)
      die "clever check failed ($failures of $count files; logs in $check_logs)"
    }
  note "clever check: $count files ok"
}

step_clippy() {
  local timeout_seconds
  timeout_seconds=$(step_timeout clippy 900)
  note "cargo clippy --locked --workspace --all-targets -- -D warnings (timeout=${timeout_seconds}s)"
  timeout --kill-after=30 "$timeout_seconds" cargo clippy --locked --workspace --all-targets -- -D warnings
}

step_test() {
  local timeout_seconds
  timeout_seconds=$(step_timeout test 1200)
  note "cargo test --locked --workspace (timeout=${timeout_seconds}s)"
  timeout --kill-after=30 "$timeout_seconds" cargo test --locked --workspace
}

step_examples() {
  local timeout_seconds project package
  timeout_seconds=$(step_timeout examples 600)

  for project in "${EXAMPLE_PROJECTS[@]}"; do
    note "CLI check: $project"
    timeout --kill-after=30 "$timeout_seconds" \
      cargo run --locked --quiet -p clever-i18n-cli -- check -c "$project/clever-i18n.toml"
    note "CLI gen --check (drift detection): $project"
    timeout --kill-after=30 "$timeout_seconds" \
      cargo run --locked --quiet -p clever-i18n-cli -- gen --check -c "$project/clever-i18n.toml"
  done

  for package in "${CLEVER_PACKAGES[@]}"; do
    note "clever lock: $package"
    timeout --kill-after=30 "$timeout_seconds" "$CLEVER" lock "$package"
  done

  for package in "${CLEVER_PACKAGES[@]}"; do
    note "clever test-pkg: $package"
    timeout --kill-after=30 "$timeout_seconds" "$CLEVER" test-pkg "$package"
  done
}

verify_prove_module() {
  local file=$1
  local unproven_policy=$2
  local min_proven=$3
  local timeout_seconds=$4
  shift 4
  local -a extra_items=("$@")

  note "proving $file (timeout=${timeout_seconds}s)"
  local output prove_status=0 prove_log
  prove_log="$log_dir/prove/$(printf '%s' "$file" | tr '/' '_').log"
  output=$(timeout --kill-after=30 "$timeout_seconds" "$CLEVER" prove "$file" --incremental 2>&1) \
    || prove_status=$?
  printf '%s\n' "$output" >"$prove_log"
  printf '%s\n' "$output"
  if [ "$prove_status" -ne 0 ]; then
    die "clever prove exited with status $prove_status on $file"
  fi

  if printf '%s\n' "$output" | grep -iEq '^[[:space:]]*failed([[:space:]]|$)'; then
    die "failed proof verdict(s) detected in $file"
  fi

  local unproven_lines unexpected_unproven=""
  unproven_lines=$(printf '%s\n' "$output" | grep -iE '^[[:space:]]*unproven([[:space:]]|$)' || true)
  if [ -n "$unproven_lines" ]; then
    case "$unproven_policy" in
      none)
        unexpected_unproven=$unproven_lines
        ;;
      eq)
        unexpected_unproven=$(printf '%s\n' "$unproven_lines" \
          | grep -Ev '^[[:space:]]*unproven[[:space:]]+Eq\.[A-Za-z0-9_]+<[^>]+>[[:space:]]*$' || true)
        ;;
      eq_ord)
        unexpected_unproven=$(printf '%s\n' "$unproven_lines" \
          | grep -Ev '^[[:space:]]*unproven[[:space:]]+(Eq|Ord)\.[A-Za-z0-9_]+<[^>]+>[[:space:]]*$' || true)
        ;;
      *)
        die "unknown unproven policy '$unproven_policy'"
        ;;
    esac
    if [ -n "$unexpected_unproven" ]; then
      echo "verify: unexpected unproven obligation(s) in $file:" >&2
      printf '%s\n' "$unexpected_unproven" >&2
      exit 1
    fi
  fi

  local user_laws
  user_laws=$(sed -nE 's/^[[:space:]]*law[[:space:]]+([A-Za-z_][A-Za-z0-9_]*).*/\1/p' "$file")
  [ -n "$user_laws" ] || die "no user laws found in $file"

  local law_count=0 item
  while IFS= read -r item; do
    [ -z "$item" ] && continue
    law_count=$((law_count + 1))
    if ! printf '%s\n' "$output" | grep -Eq "^proven([[:space:]]+\(clever kernel\))?[[:space:]]+${item}([[:space:]]|$)"; then
      die "user law '$item' in $file was not reported as proven"
    fi
  done <<< "$user_laws"

  local extra_count=0 escaped_item
  if [ "${#extra_items[@]}" -gt 0 ]; then
    for item in "${extra_items[@]}"; do
      [ -z "$item" ] && continue
      extra_count=$((extra_count + 1))
      escaped_item=$(printf '%s' "$item" | sed 's/[.[\*^()+?{|$]/\\&/g')
      if ! printf '%s\n' "$output" | grep -Eq "^proven([[:space:]]+\(clever kernel\))?[[:space:]]+${escaped_item}([[:space:]]|$)"; then
        die "required obligation '$item' in $file was not reported as proven"
      fi
    done
  fi

  local module_total=$((law_count + extra_count))
  if [ "$module_total" -lt "$min_proven" ]; then
    die "$file proven user obligations ($module_total) below baseline ($min_proven)"
  fi
  TOTAL_USER_PROVEN=$((TOTAL_USER_PROVEN + module_total))
  note "ok: $file ($law_count user laws + $extra_count extra obligation(s) = $module_total proven, baseline >= $min_proven)"
}

step_prove() {
  local timeout_seconds admit_status=0 prove_logs
  timeout_seconds=$(step_timeout prove 600)
  check_lean_prereq

  prove_logs="$log_dir/prove"
  rm -rf -- "${prove_logs:?}"
  mkdir -p -- "$prove_logs"

  grep -En '(^|[^[:alnum:]_])(sorry|admit|axiom)([^[:alnum:]_]|$)' runtime/src/*.clvr || admit_status=$?
  if [ "$admit_status" -eq 0 ]; then
    die "forbidden proof bypass token (sorry/admit/axiom) found in runtime/src/*.clvr"
  elif [ "$admit_status" -ne 1 ]; then
    die "grep exited with unexpected status $admit_status while scanning runtime/src/*.clvr"
  fi
  note "ok: zero sorry/admit/axiom tokens in runtime/src/*.clvr"

  TOTAL_USER_PROVEN=0
  verify_prove_module runtime/src/locale.clvr eq 20 "$timeout_seconds" matchLocale.ensures.0
  verify_prove_module runtime/src/plural.clvr none 19 "$timeout_seconds"
  verify_prove_module runtime/src/bidi.clvr eq 12 "$timeout_seconds"
  verify_prove_module runtime/src/format.clvr eq_ord 20 "$timeout_seconds"

  if [ "$TOTAL_USER_PROVEN" -lt 71 ]; then
    die "total proven user obligations ($TOTAL_USER_PROVEN) below baseline (71)"
  fi
  note "ok: all 4 core runtime modules strictly proven ($TOTAL_USER_PROVEN user obligations >= 71)"
}

# ---- driver --------------------------------------------------------------------------------

if [ "${1:-}" = "--list" ]; then
  echo "core: ${CORE_STEPS[*]}"
  exit 0
fi

steps=("$@")
if [ "${#steps[@]}" -eq 0 ]; then steps=("${CORE_STEPS[@]}"); fi
for step in "${steps[@]}"; do
  case " ${CORE_STEPS[*]} " in
    *" $step "*) ;;
    *) die "unknown step '$step' (scripts/verify.sh --list)" ;;
  esac
done

need_lean_in_prereqs=0
if [ "${CLEVER_I18N_VERIFY_REQUIRE_LEAN:-0}" = "1" ]; then
  need_lean_in_prereqs=1
else
  for step in "${steps[@]}"; do
    if [ "$step" = "prove" ]; then
      need_lean_in_prereqs=1
      break
    fi
  done
fi

for variable in CLEVER_TOOLCHAIN CLEVER_TOOLCHAIN_VERSION CLEVER_STD; do
  if [ -n "${!variable+set}" ]; then
    note "ignoring $variable=${!variable} (the pin in clever-toolchain applies)"
    unset "$variable"
  fi
done

keep_logs=1
if [ -n "${CLEVER_I18N_VERIFY_LOG_DIR:-}" ]; then
  log_parent=$(cd -- "$caller_dir" && mkdir -p -- "$CLEVER_I18N_VERIFY_LOG_DIR" && cd -- "$CLEVER_I18N_VERIFY_LOG_DIR" && pwd -P) \
    || die "cannot create CLEVER_I18N_VERIFY_LOG_DIR '$CLEVER_I18N_VERIFY_LOG_DIR'"
else
  log_parent=$(cd -- "$caller_dir" && mkdir -p -- "${TMPDIR:-/tmp}" && cd -- "${TMPDIR:-/tmp}" && pwd -P) \
    || die "cannot access temporary log directory '${TMPDIR:-/tmp}'"
  keep_logs=0
fi
log_dir=$(mktemp -d "$log_parent/verify-run.XXXXXX") \
  || die "cannot create run log directory under '$log_parent'"

CLEVER=$(resolve_clever) || die "no usable clever toolchain"
mkdir -p -- "$log_dir/bin"
ln -sfn -- "$CLEVER" "$log_dir/bin/clever"
CLEVER_BIN=$CLEVER
PATH="$log_dir/bin:$PATH"
export CLEVER CLEVER_BIN PATH
note "clever: $CLEVER (also CLEVER_BIN, and \`clever\` on PATH via $log_dir/bin)"

note "steps: ${steps[*]}; logs in $log_dir"
for step in "${steps[@]}"; do
  echo
  echo "==> $step"
  started=$(date +%s)
  set +e
  ( set -e; "step_$step" )
  status=$?
  set -e
  if [ "$status" -ne 0 ]; then
    echo "verify: step '$step' FAILED (exit $status) after $(( $(date +%s) - started ))s (logs in $log_dir)" >&2
    exit 1
  fi
  echo "<== $step ok ($(( $(date +%s) - started ))s)"
done

echo
note "all steps passed: ${steps[*]}"
if [ "$keep_logs" -eq 0 ]; then rm -rf -- "$log_dir"; fi
