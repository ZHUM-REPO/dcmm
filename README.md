# DCMM updates

This branch holds what installed copies of Deadlock Custom Mod Manager (DCMM)
look at to update themselves. It contains no source code; that is on `main`.

- `latest.json`: the newest version, the installer's size and SHA-256, and an
  Ed25519 signature over them. DCMM accepts it only if the signature matches
  the public key built into the program.
- `DCMM-<version>-setup.exe`: the installer for that version. To install DCMM
  by hand, download the newest one and run it.

Files here are produced by `packaging/release/make-update.sh` on `main`.
