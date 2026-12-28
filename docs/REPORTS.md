# Reading a report

What to do with a file called `dcmm-report-….zip`. People make one with "Report a
problem" in DCMM and attach it to an [issue](https://github.com/ZHUM-REPO/dcmm/issues),
or send it in a chat. It is an ordinary zip with text files.

## Where to look, in this order

1. **`problem.txt`** is made for reading. From the top: DCMM's version and the PC, what
   the person wrote, the error as it was shown, the last steps in the window before it,
   what the rest of DCMM wrote in that minute, and the last warnings and errors.
2. **`logs/dcmm.log`** has everything. Search it for the time of the error, then read
   upwards: the line that says *why* mostly stands a few lines above the one that says
   *that*. `[ERROR]` is a fault, `[WARN]` something that was refused for a reason or that
   DCMM got around. Lines with `[ui]` are from the window: each command with how long it
   took, each page that was opened, each message somebody saw. Older logs lie beside it.
3. **`summary.txt`**: is the game found, are the mods on, does the game's folder hold what
   it should (`inSync`), which settings differ from the usual ones.
4. **`addons.txt`** and **`gameinfo.gi`**: files another program put there, or lines another
   program changed.
5. **`library.json`** and **`profiles.json`**: which mods, which of their files, in which
   order. Good for rebuilding the situation.
6. **`state/`**: how the last games ended, a search for a broken mod that is going on.
7. **`crash/`**: only if the person ticked it. The game's own crash report (a minidump).

The log says at each start which version of DCMM and Windows it is, and at each end that
DCMM was closed. A start without such an end above it means that DCMM crashed, or was
ended from outside.

## What is not in it

The connected Steam account, passwords, the proxy, notes, pictures, favorites. The names
of the home folder, the PC, the Steam profile and account, and the numbers of Steam
accounts are replaced by `~`, `(this PC)`, `(player)`, `(steam account)` and `(account)`.
Everybody can read an issue and open what is attached to it, so anything that slips
through belongs into `crates/dcmm-core/src/report.rs` (`Private`), with a test.

## Kinds of errors

| Kind | What it is |
|---|---|
| `io` | A file could not be read or written: a full drive, missing rights, a virus scanner |
| `gameinfo` | `gameinfo.gi` is not as DCMM knows it |
| `bad_data` | One of DCMM's own files is damaged (its copy mostly takes over) |
| `internal` | A fault in DCMM's program: `problem.txt` or the log names the place |
| `window` | A fault in the window: the detail below the error names the place |
| `crash` | DCMM broke, or ended without closing |
| `start` | DCMM could not open its window, or nothing came up in it |
| `archive`, `invalid_vpk` | A mod's file could not be read |

Everything else (`network`, `invalid`, `not_found`, …) is a refusal with a reason and has no
"Report" button.
