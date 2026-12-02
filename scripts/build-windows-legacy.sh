#!/usr/bin/env bash
# Build CDCH Research Studio for Windows 7, 8 and 8.1 (target x86_64-win7-windows-gnu).
#
# The standard Windows target needs Windows 10, so this cross-compiles (tested on macOS)
# to Rust's tier-3 "win7" target with mingw-w64, rebuilding the standard library from
# source (-Zbuild-std, enabled on the pinned stable toolchain with RUSTC_BOOTSTRAP=1).
# All settings are passed on the cargo command line only; nothing is written to the
# environment or to cargo configuration.
#
# By default the build has the simplified (Workbench) screens only (feature
# simplified-only). Afterwards the executable's imports are checked for functions that
# exist only on Windows 10 or newer, which is enough for Windows 8.1; Windows 7 is not
# checked.
#
# Requirements: mingw-w64 (macOS: brew install mingw-w64) and rust-src for the pinned
# toolchain (rustup component add rust-src). The program needs the Universal C Runtime,
# which Windows 8.1 has only with update KB2999226 (docs/PLATFORM_SUPPORT.md).
#
# Usage: scripts/build-windows-legacy.sh [options]
#   --with-advanced   keep the advanced interface and the mode switch
#   --features LIST   extra cargo features, comma-separated
#   --debug           debug build instead of release
#   --out DIR         copy the .exe into DIR
#   --no-audit        skip the import check
#   -h, --help        show this help
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
target="x86_64-win7-windows-gnu"
mingw="${MINGW_TRIPLE:-x86_64-w64-mingw32}"

simplified_only=1
extra_features=""
profile="release"
out=""
audit=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --with-advanced) simplified_only=0 ;;
    --features) extra_features="${2:?--features needs a list}"; shift ;;
    --debug) profile="debug" ;;
    --out) out="${2:?--out needs a directory}"; shift ;;
    --no-audit) audit=0 ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
  shift
done

# Prerequisites.
command -v "$mingw-gcc" >/dev/null \
  || { echo "$mingw-gcc not found; install mingw-w64 (macOS: brew install mingw-w64)" >&2; exit 1; }
toolchain="$(cd "$root" && rustup show active-toolchain | cut -d' ' -f1)"
rustup component list --toolchain "$toolchain" --installed | grep '^rust-src' >/dev/null \
  || { echo "rust-src is missing for $toolchain; run: rustup component add rust-src --toolchain $toolchain" >&2; exit 1; }

features="$extra_features"
if [[ $simplified_only -eq 1 ]]; then
  features="simplified-only${features:+,$features}"
fi
args=(build -Zbuild-std --target "$target" -p cdch-research-studio)
[[ "$profile" == "release" ]] && args+=(--release)
[[ -n "$features" ]] && args+=(--features "$features")

echo "toolchain $toolchain, target $target, profile $profile, features: ${features:-none}"
(
  cd "$root"
  env RUSTC_BOOTSTRAP=1 \
    CARGO_TARGET_X86_64_WIN7_WINDOWS_GNU_LINKER="$mingw-gcc" \
    CC_x86_64_win7_windows_gnu="$mingw-gcc" \
    CXX_x86_64_win7_windows_gnu="$mingw-g++" \
    AR_x86_64_win7_windows_gnu="$mingw-ar" \
    cargo "${args[@]}"
)
exe="${CARGO_TARGET_DIR:-$root/target}/$target/$profile/cdch-research-studio.exe"
[[ -f "$exe" ]] || { echo "build finished but $exe is missing" >&2; exit 1; }

if [[ $audit -eq 1 ]]; then
  # Functions that exist only on Windows 10 or newer; importing any of them stops the
  # program from starting on Windows 7-8.1.
  win10_only="ProcessPrng GetDpiForWindow GetDpiForSystem GetSystemMetricsForDpi
    AdjustWindowRectExForDpi SystemParametersInfoForDpi EnableNonClientDpiScaling
    SetThreadDpiAwarenessContext GetThreadDpiAwarenessContext SetProcessDpiAwarenessContext
    AreDpiAwarenessContextsEqual GetAwarenessFromDpiAwarenessContext
    GetWindowDpiAwarenessContext IsValidDpiAwarenessContext GetDpiFromDpiAwarenessContext
    GetSystemDpiForProcess SetThreadDescription GetThreadDescription VirtualAlloc2
    MapViewOfFile3"
  imports="$("$mingw-objdump" -p "$exe" | awk '
    /DLL Name:/ { dll = $3; next }
    /^\t[0-9a-f]+[ \t]+<none>[ \t]+[0-9a-f]+[ \t]+[^ \t]+/ { print dll, $4 }')"
  [[ -n "$imports" ]] || { echo "could not read the imports from $mingw-objdump -p" >&2; exit 1; }
  # BSD awk rejects newlines in -v values, so pass the list on one line.
  bad="$(awk -v list="${win10_only//$'\n'/ }" '
    BEGIN { n = split(list, names); for (i = 1; i <= n; i++) win10[names[i]] = 1 }
    $2 in win10' <<<"$imports")"
  if [[ -n "$bad" ]]; then
    echo "imports that need Windows 10 or newer:" >&2
    printf '%s\n' "$bad" >&2
    exit 1
  fi
  echo "imports: $(wc -l <<<"$imports" | tr -d ' ') functions, none Windows 10-only"
  if grep -q '^api-ms-win-crt-' <<<"$imports"; then
    echo "note: needs the Universal C Runtime (on Windows 8.1: update KB2999226)"
  fi
fi

if [[ -n "$out" ]]; then
  mkdir -p "$out"
  cp "$exe" "$out/"
  echo "copied to $out/$(basename "$exe")"
else
  echo "built $exe"
fi
