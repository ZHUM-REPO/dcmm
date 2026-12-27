#!/usr/bin/env bash
# Prepares one DCMM release for the self-updater: writes the signed version
# file next to a copy of the installer.
#
#   DCMM_UPDATE_KEY=<private key .pem> \
#     packaging/release/make-update.sh <DCMM-x.y.z-setup.exe> <output folder> [notes] [experimental|stable]
#
# The output folder then holds exactly what belongs on the `updates` branch of
# the repository:
#
#   channels/experimental.json   what copies that follow Experimental look at (every version)
#   channels/stable.json         with "stable": what the others look at instead
#   DCMM-x.y.z-setup.exe         what they download
#
# Every version goes out as "experimental" first. A finished one that was tried
# in the running game is announced again with "stable", with the same
# installer; the first of those is 1.0.0. Then
# packaging/release/downloads.sh writes the branch's README with both links.
#
# Copies from before 1.0.0.30 counted versions in another way (1.28.0 for
# 1.0.0.28) and cannot read a fourth number. They look at latest.json and
# stable.json in the output folder itself, where the same installer stands under
# a number of the old kind: 1.30.0 for 1.0.0.30, 1.1000.0 for 1.1.0. For "stable" that is
# written each time. For "experimental" it was needed once, with 1.0.0.30
# (BRIDGE=1): from there a copy goes on by itself.
#
# The private key is the Ed25519 key whose public half is PUBLIC_KEY in
# crates/dcmm-core/src/selfupdate.rs. It is NOT in the repository and must
# never be committed: whoever has it and can write to the `updates` branch can
# make every installed DCMM install a file. Create a new pair with
#   openssl genpkey -algorithm ed25519 -out dcmm-update-private.pem
#   openssl pkey -in dcmm-update-private.pem -pubout -outform DER | tail -c 32 | base64
# and put the second command's output into PUBLIC_KEY (copies of DCMM built
# with the old key then no longer accept new releases).
#
# Needs: openssl 3, sha256sum.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"

usage="usage: make-update.sh <DCMM-x.y.z-setup.exe> <output folder> [notes] [experimental|stable]"
installer="${1:?$usage}"
out_dir="${2:?$usage}"
notes="${3:-}"
case "${4:-experimental}" in
  experimental) version_file=channels/experimental.json; old_file=${BRIDGE:+latest.json} ;;
  stable) version_file=channels/stable.json; old_file=stable.json ;;
  *) echo "error: the channel is experimental or stable, not $4" >&2; exit 1 ;;
esac
key="${DCMM_UPDATE_KEY:?set DCMM_UPDATE_KEY to the private key file (.pem)}"

[ -f "$installer" ] || { echo "error: $installer does not exist" >&2; exit 1; }
[ -f "$key" ] || { echo "error: key file $key does not exist" >&2; exit 1; }

name="$(basename "$installer")"
case "$name" in
  DCMM-[0-9]*.[0-9]*.[0-9]*-setup.exe) ;;
  *) echo "error: the installer must be called DCMM-<version>-setup.exe, not $name" >&2; exit 1 ;;
esac
version="${name#DCMM-}"; version="${version%-setup.exe}"

# The program refuses a version file whose version is not its own spelling.
source_version="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$root/src-tauri/tauri.conf.json" | head -n 1 | tr + .)"
if [ "$version" != "$source_version" ]; then
  echo "warning: the installer says $version, the source says $source_version" >&2
fi

# The key must be the one the program trusts.
trusted="$(sed -n 's/^pub const PUBLIC_KEY: &str = "\([^"]*\)";.*/\1/p' "$root/crates/dcmm-core/src/selfupdate.rs")"
mine="$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | base64)"
if [ "$trusted" != "$mine" ]; then
  echo "error: this key is not the one built into DCMM (PUBLIC_KEY in selfupdate.rs)" >&2
  exit 1
fi

size="$(wc -c < "$installer" | tr -d ' ')"
sha256="$(sha256sum "$installer" | cut -d' ' -f1)"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# JSON string escaping for the notes (backslash, quote, newlines).
escaped_notes="$(printf '%s' "$notes" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | awk 'BEGIN{ORS=""} NR>1{print "\\n"} {print}')"

# announce <version> <version file>: puts the installer there under this
# version, and signs that.
announce() {
  local version="$1" file="$2" name="DCMM-$1-setup.exe" signature
  # Exactly the bytes dcmm_core::selfupdate::signed_message produces.
  printf 'dcmm-update-v1\n%s\n%s\n%s\n' "$version" "$sha256" "$size" > "$work/message"
  openssl pkeyutl -sign -inkey "$key" -rawin -in "$work/message" -out "$work/signature"
  signature="$(base64 -w0 "$work/signature")"
  mkdir -p "$(dirname "$out_dir/$file")"
  [ "$installer" -ef "$out_dir/$name" ] || cp "$installer" "$out_dir/$name"
  cat > "$out_dir/$file" <<JSON
{
  "version": "$version",
  "notes": "$escaped_notes",
  "published": "$(date -u +%Y-%m-%d)",
  "installer": {
    "name": "$name",
    "url": "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/$name",
    "size": $size,
    "sha256": "$sha256"
  },
  "signature": "$signature"
}
JSON
  echo "wrote $out_dir/$file and $out_dir/$name"
}

announce "$version" "$version_file"
if [ -n "$old_file" ]; then
  IFS=. read -r major stable fixes experimental <<< "$version"
  announce "$major.$((stable * 1000 + fixes * 100 + ${experimental:-0})).0" "$old_file"
fi
echo "  version $version, $size bytes, sha256 $sha256"
echo "check it with the program's own rules before publishing:"
echo "  DCMM_VERIFY_UPDATE=$out_dir cargo test -p dcmm-core published_update -- --nocapture"
