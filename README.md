# Get DCMM

| Channel | Windows setup program | |
|---|---|---|
| **Stable** | [DCMM 1.0.0](https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-1.0.0-setup.exe) | finished and tried in the running game; the one to take |
| **Experimental** | [DCMM 1.0.0.30](https://raw.githubusercontent.com/ZHUM-REPO/dcmm/updates/DCMM-1.0.0.30-setup.exe) | the newest version, as soon as it is built |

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
