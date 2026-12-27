#!/usr/bin/env bash
# Writes the README of the `updates` branch: what the files there are, with a
# link to the newest Stable version and to the newest one of all.
#
#   packaging/release/downloads.sh <checkout of the updates branch>
#
# The versions are read from channels/experimental.json and channels/stable.json
# in that folder.
set -euo pipefail

dir="${1:?usage: downloads.sh <checkout of the updates branch>}"
[ -f "$dir/channels/experimental.json" ] || { echo "error: $dir has no channels/experimental.json" >&2; exit 1; }

# The first "name" in a version file is the installer's.
installer() { sed -n 's/^[[:space:]]*"name"[[:space:]]*:[[:space:]]*"\(DCMM-[0-9.]*-setup\.exe\)".*/\1/p' "$1" | head -n 1; }
version() { local name="${1#DCMM-}"; echo "${name%-setup.exe}"; }
row() { echo "| **$1** | [DCMM $(version "$2")](https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/$2) | $3 |"; }

experimental="$(installer "$dir/channels/experimental.json")"
stable=""
[ -f "$dir/channels/stable.json" ] && stable="$(installer "$dir/channels/stable.json")"
for name in "$experimental" $stable; do
  [ -f "$dir/$name" ] || { echo "error: $name is announced and not there" >&2; exit 1; }
done

{
  cat <<'HEAD'
# Get DCMM

| Channel | Windows setup program | |
|---|---|---|
HEAD
  [ -n "$stable" ] && row Stable "$stable" "finished and tried in the running game; the one to take"
  row Experimental "$experimental" "the newest version, as soon as it is built"
  [ -n "$stable" ] || printf '\nThe first Stable version will be 1.0.\n'
  cat <<'TEXT'

Version 1.2.0 is one for Stable, 1.2.1 the same with bugs fixed, and 1.2.1.19 the
nineteenth Experimental version after that.

Run it once; from then on DCMM updates itself. Windows SmartScreen shows
"Windows protected your PC" because the program is not code-signed: choose
**More info**, then **Run anyway**. Which versions a copy fetches is chosen in
**Settings > Application > Update channel**.

## What is on this branch

Installed copies of Deadlock Custom Mod Manager (DCMM) look here to update
themselves. There is no source code on it; that is on `main`.

- `channels/experimental.json`: the newest version (Experimental), the installer's
  size and SHA-256, and an Ed25519 signature over them. DCMM accepts it only if the
  signature matches the public key built into the program.
- `channels/stable.json`: the same for the newest Stable version.
- `DCMM-<version>-setup.exe`: the installer for that version.
- `latest.json` and `stable.json`: for copies from before 1.0.0.30. They count
  versions in the old way, in which 1.0.0.28 was 1.28.0, so `DCMM-1.30.0-setup.exe`
  is 1.0.0.30.

The files are produced by the scripts in `packaging/release` on `main`.
TEXT
} > "$dir/README.md"
echo "wrote $dir/README.md: Stable ${stable:-none}, Experimental $experimental"
