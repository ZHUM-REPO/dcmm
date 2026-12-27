#!/usr/bin/env bash
# Builds the Windows installer (DCMM-<version>-setup.exe) from an already
# built program, with plain NSIS. Works on Windows (Git Bash) and on Linux.
#
#   packaging/windows/build-installer.sh <folder with dcmm.exe> [output folder]
#
# The folder is where cargo put the release build, for example
#   target/release                              (built on Windows)
#   target/x86_64-pc-windows-gnu/release        (cross-built with MinGW)
# If WebView2Loader.dll lies next to dcmm.exe (GNU builds), it is packed too.
#
# Needs: makensis (NSIS 3; `apt install nsis`, or https://nsis.sourceforge.io).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"

app_dir="${1:?usage: build-installer.sh <folder with dcmm.exe> [output folder]}"
out_dir="${2:-$root/target/installer}"

[ -f "$app_dir/dcmm.exe" ] || { echo "error: no dcmm.exe in $app_dir" >&2; exit 1; }
command -v makensis >/dev/null || { echo "error: makensis (NSIS 3) is not installed" >&2; exit 1; }

# The version comes from the app's own configuration.
version="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$root/src-tauri/tauri.conf.json" | head -n 1)"
[ -n "$version" ] || { echo "error: no version found in src-tauri/tauri.conf.json" >&2; exit 1; }
# Tauri writes the fourth number behind a plus sign; Windows wants four in any case.
file_version="$version.0"
[ "$version" = "${version/+/.}" ] || file_version="${version/+/.}"
version="${version/+/.}"

mkdir -p "$out_dir"
app_dir="$(cd "$app_dir" && pwd)"
out_file="$(cd "$out_dir" && pwd)/DCMM-$version-setup.exe"

if [ -f "$app_dir/WebView2Loader.dll" ]; then
  echo "packing dcmm.exe and WebView2Loader.dll from $app_dir"
else
  echo "packing dcmm.exe from $app_dir (no WebView2Loader.dll next to it: fine for MSVC builds)"
fi

makensis -V2 -INPUTCHARSET UTF8 \
  "-DVERSION=$version" \
  "-DFILE_VERSION=$file_version" \
  "-DAPP_DIR=$app_dir" \
  "-DICON=$root/src-tauri/icons/icon.ico" \
  "-DOUT_FILE=$out_file" \
  "$here/installer.nsi"

echo "installer: $out_file ($(wc -c < "$out_file") bytes)"
