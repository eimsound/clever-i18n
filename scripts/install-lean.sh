#!/usr/bin/env bash
# Install the Lean 4 toolchain required by the installed Clever toolchain's `toolchain.toml`
# from its official GitHub release archive, checked against a SHA-256 recorded here, into DEST
# (default: $HOME/.cache/clever-i18n/lean).
#
#   bin_dir=$(scripts/install-lean.sh [--toolchain-toml PATH] [DEST])
#   export PATH="$bin_dir:$PATH"
#   export CLEVER_LEAN="$bin_dir/lean"
#
# Prints the toolchain's absolute bin directory on stdout (a relative DEST is taken from the
# calling directory); progress goes to stderr; any failure exits non-zero with nothing on stdout.
# Nothing else is changed: no shell profiles, no PATH, no ~/.elan. Rerunning with the toolchain
# already in place only re-checks `lean --version` (with LEAN_SYSROOT and ELAN_TOOLCHAIN cleared).
#
# The Lean version comes from Clever's `toolchain.toml` (the single pin). The table below must
# hold a checksum for that version and this platform, or the install fails: a new Lean pin needs
# its checksums added here from the leanprover/lean4 GitHub release asset digests.
set -euo pipefail

caller_dir=$PWD
repo_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)

# version-platform  sha256  size_in_bytes
# Source: https://github.com/leanprover/lean4/releases/tag/v4.34.0 (GitHub release asset digests).
CHECKSUMS=(
  "4.34.0-linux caaa98356098c85dc0fcbbd28e1ec66f39eb6551829972b752ff20e1286b646b 580367391"
  "4.34.0-linux_aarch64 40b04fdb7fb849d3c80e10c3bbeebc7b7354b6d3f07450b9168c2149b40d2a82 581973544"
)
RELEASE_URL=https://github.com/leanprover/lean4/releases/download

die() { echo "install-lean: $*" >&2; exit 1; }
say() { echo "install-lean: $*" >&2; }

toolchain_toml=""
dest=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --toolchain-toml)
      [ "$#" -ge 2 ] || die "--toolchain-toml requires a path"
      toolchain_toml=$2
      shift 2
      ;;
    --toolchain-toml=*)
      toolchain_toml=${1#--toolchain-toml=}
      shift
      ;;
    -h | --help)
      echo "usage: scripts/install-lean.sh [--toolchain-toml PATH] [DEST]" >&2
      exit 0
      ;;
    -*)
      die "unknown option '$1' (usage: scripts/install-lean.sh [--toolchain-toml PATH] [DEST])"
      ;;
    *)
      [ -z "$dest" ] || die "usage: scripts/install-lean.sh [--toolchain-toml PATH] [DEST]"
      dest=$1
      shift
      ;;
  esac
done

if [ -z "$dest" ]; then
  dest=${XDG_CACHE_HOME:-$HOME/.cache}/clever-i18n/lean
fi
[ -n "$dest" ] || die "DEST is empty"
if [[ $dest != /* ]]; then dest=$caller_dir/$dest; fi

find_toolchain_toml() {
  local candidate="" output directory resolved clever_version clever_platform cached
  for candidate in "${CLEVER:-}" "${CLEVER_BIN:-}" "$(type -P clever 2>/dev/null || true)"; do
    [ -n "$candidate" ] || continue
    if [[ $candidate != */* ]]; then
      candidate=$(type -P -- "$candidate" 2>/dev/null || true)
    elif [[ $candidate != /* ]]; then
      candidate=$caller_dir/$candidate
    fi
    [ -x "$candidate" ] || continue
    if output=$(cd -- "$repo_root" && "$candidate" toolchain show 2>/dev/null </dev/null); then
      directory=${output#*$'\n'}
      if [ -f "$directory/toolchain.toml" ]; then
        echo "$directory/toolchain.toml"
        return 0
      fi
    fi
    resolved=$(realpath -e -- "$candidate" 2>/dev/null || echo "$candidate")
    directory=$(dirname -- "$(dirname -- "$resolved")")
    if [ -f "$directory/toolchain.toml" ]; then
      echo "$directory/toolchain.toml"
      return 0
    fi
  done

  if [ -f "$repo_root/clever-toolchain" ]; then
    clever_version=$(sed -e 's/#.*//' -e 's/[[:space:]]//g' "$repo_root/clever-toolchain" | grep -v '^$' | head -n 1 || true)
    case "$(uname -s):$(uname -m)" in
      Linux:x86_64) clever_platform=linux-x86_64 ;;
      Linux:aarch64 | Linux:arm64) clever_platform=linux-arm64 ;;
      *) clever_platform="" ;;
    esac
    if [ -n "$clever_version" ] && [ -n "$clever_platform" ]; then
      cached=${XDG_CACHE_HOME:-$HOME/.cache}/clever-i18n/clever/clever-$clever_version-$clever_platform/toolchain.toml
      if [ -f "$cached" ]; then
        echo "$cached"
        return 0
      fi
    fi
  fi
  return 1
}

if [ -n "$toolchain_toml" ]; then
  if [[ $toolchain_toml != /* ]]; then toolchain_toml=$caller_dir/$toolchain_toml; fi
else
  toolchain_toml=$(find_toolchain_toml) \
    || die "cannot find Clever toolchain.toml (install Clever first or pass --toolchain-toml PATH)"
fi
[ -f "$toolchain_toml" ] || die "toolchain.toml not found: '$toolchain_toml'"

raw_version=$(sed -nE 's/^[[:space:]]*lean[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$toolchain_toml" | head -n 1)
version=${raw_version#v}
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] \
  || die "$toolchain_toml holds no valid lean version: '$raw_version'"

case "$(uname -s):$(uname -m)" in
  Linux:x86_64) platform=linux ;;
  Linux:aarch64 | Linux:arm64) platform=linux_aarch64 ;;
  *) die "no pinned Lean archive for $(uname -s) $(uname -m)" ;;
esac

expected_sha256="" expected_size=""
for entry in "${CHECKSUMS[@]}"; do
  read -r key sha256 size <<<"$entry"
  if [ "$key" = "$version-$platform" ]; then expected_sha256=$sha256 expected_size=$size; fi
done
[ -n "$expected_sha256" ] \
  || die "no pinned checksum for Lean $version ($platform); add it to CHECKSUMS in scripts/install-lean.sh"

top=lean-$version-$platform
install_dir=$dest/$top
check_version() {
  local output
  output=$(cd / && env -u LEAN_SYSROOT -u ELAN_TOOLCHAIN "$install_dir/bin/lean" --version) || return 1
  case "$output" in
    "Lean (version $version,"* | "Lean (version $version)"*) say "$output"; return 0 ;;
    *) say "unexpected version output: $output"; return 1 ;;
  esac
}

if [ -x "$install_dir/bin/lean" ] && check_version; then
  echo "$install_dir/bin"
  exit 0
fi

for tool in curl tar zstd sha256sum mktemp; do
  command -v "$tool" >/dev/null || die "missing $tool"
done
mkdir -p -- "$dest"
staging=$(mktemp -d "$dest/.staging.XXXXXX")
trap 'rm -rf -- "$staging"' EXIT
archive=$staging/$top.tar.zst
url=$RELEASE_URL/v$version/$top.tar.zst

say "downloading $url"
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
  --connect-timeout 15 --max-time 900 --retry 3 --output "$archive" "$url"

actual_size=$(stat -c %s "$archive")
[ "$actual_size" = "$expected_size" ] || die "size mismatch: got $actual_size, expected $expected_size"
echo "$expected_sha256  $archive" | sha256sum --check --strict --quiet - \
  || die "SHA-256 mismatch for $top.tar.zst"
say "sha256 ok: $expected_sha256"

# Every member must be a plain file, directory, or safe relative symlink under the one top
# directory: no absolute paths, no `..`, no devices or hardlinks, no escaping symlink targets.
unset TAR_OPTIONS
types=$(tar --zstd -tvf "$archive" | cut -c1 | LC_ALL=C sort -u | tr -d '\n')
case "$types" in
  *[!dl-]*) die "archive has unsupported member types ($types)" ;;
esac
tar --zstd -tf "$archive" | LC_ALL=C awk -v top="$top" '
  $0 ~ /^\// || $0 ~ /(^|\/)\.\.(\/|$)/ { bad = 1 }
  $0 != top && $0 != top "/" && index($0, top "/") != 1 { bad = 1 }
  END { exit bad }' || die "archive has a path outside $top/"
tar --zstd -tvf "$archive" | LC_ALL=C awk '
  substr($0, 1, 1) == "l" {
    arrow = index($0, " -> ")
    if (arrow == 0) { bad = 1; next }
    target = substr($0, arrow + 4)
    if (target == "" || target ~ /^\// || target ~ /(^|\/)\.\.(\/|$)/) { bad = 1 }
  }
  END { exit bad }' || die "archive has an unsafe symlink target"

mkdir -- "$staging/unpacked"
tar --zstd -xf "$archive" -C "$staging/unpacked" --no-same-owner
[ -x "$staging/unpacked/$top/bin/lean" ] || die "archive is not a Lean toolchain"

rm -rf -- "$install_dir"
mv -- "$staging/unpacked/$top" "$install_dir"
check_version || die "installed lean does not report version $version"
echo "$install_dir/bin"
