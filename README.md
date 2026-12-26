# Get DCMM

| Channel | Windows setup program | |
|---|---|---|
| **Stable** | [DCMM 1.0.0](https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-1.0.0-setup.exe) | finished and tried in the running game; the one to take |
| **Experimental** | [DCMM 1.11.0](https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-1.11.0-setup.exe) | the newest version, as soon as it is built |

Run it once; from then on DCMM updates itself. Windows SmartScreen shows
"Windows protected your PC" because the program is not code-signed: choose
**More info**, then **Run anyway**. Which versions a copy fetches is chosen in
**Settings > Application > Update channel**.

## What is on this branch

Installed copies of Deadlock Custom Mod Manager (DCMM) look here to update
themselves. There is no source code on it; that is on `main`.

- `latest.json`: the newest version (Experimental), the installer's size and
  SHA-256, and an Ed25519 signature over them. DCMM accepts it only if the
  signature matches the public key built into the program.
- `stable.json`: the same for the newest Stable version.
- `DCMM-<version>-setup.exe`: the installer for that version.

The files are produced by the scripts in `packaging/release` on `main`.
