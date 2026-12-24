#!/usr/bin/env python3
"""Collects the licenses of everything DCMM ships: the Rust crates of the
Windows and Linux builds, the JavaScript packages in the bundle, and the
projects whose file formats DCMM reads with code written after theirs.

    python3 scripts/third-party.py          writes src/assets/third-party.json
    python3 scripts/third-party.py --check  fails if that file is out of date

Run it after dependencies change. The app shows the file under
Settings > Information > Third-party notices.
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "src", "assets", "third-party.json")
TARGETS = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"]
LICENSE_NAME = re.compile(r"(?i)^(licen[sc]e|copying|notice|unlicense|copyright)([-_. ].*)?$")
MAX_TEXT = 120_000
MAX_FILES = 6


def license_files(folder):
    """License files of a package: in its folder, and those of code it
    carries in a vendor folder (UnRAR's own license, for one)."""
    found = []
    for base, depth in [(folder, 0)] + [(os.path.join(folder, "vendor"), 1)]:
        if not os.path.isdir(base):
            continue
        for path, dirs, files in os.walk(base):
            level = path[len(base):].count(os.sep)
            if depth == 0 or level >= 2:
                dirs[:] = []
            for name in sorted(files):
                if LICENSE_NAME.match(name) and len(found) < MAX_FILES:
                    full = os.path.join(path, name)
                    if os.path.getsize(full) <= MAX_TEXT:
                        found.append(full)
    return found


def read(path):
    with open(path, "rb") as f:
        text = f.read().decode("utf-8", "replace")
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").split("\n")).strip()


def rust_packages():
    shipped = {}
    for target in TARGETS:
        meta = json.loads(subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
            cwd=ROOT, check=True, capture_output=True, text=True).stdout)
        packages = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        root = next(p["id"] for p in meta["packages"] if p["name"] == "dcmm")
        stack, seen = [root], set()
        while stack:
            current = stack.pop()
            if current in seen:
                continue
            seen.add(current)
            for dep in nodes[current]["deps"]:
                # What ends up in the program: no build or test helpers.
                if any(kind["kind"] in (None, "normal") for kind in dep["dep_kinds"]):
                    stack.append(dep["pkg"])
        for ident in seen:
            package = packages[ident]
            if package["source"]:  # not DCMM's own crates
                shipped[(package["name"], package["version"])] = package
    for (name, version), package in sorted(shipped.items()):
        yield {
            "name": name,
            "version": version,
            "kind": "rust",
            "license": (package.get("license") or "see the license file").replace("/", " OR "),
            "url": package.get("repository") or package.get("homepage") or f"https://crates.io/crates/{name}",
            "files": license_files(os.path.dirname(package["manifest_path"])),
        }


def js_packages():
    lock = json.load(open(os.path.join(ROOT, "package-lock.json")))["packages"]
    for key, entry in sorted(lock.items()):
        # Types are not in the bundle; "dev" marks build tools.
        if not key or entry.get("dev") or "/@types/" in key:
            continue
        folder = os.path.join(ROOT, key)
        manifest = json.load(open(os.path.join(folder, "package.json")))
        repo = manifest.get("repository")
        url = repo.get("url") if isinstance(repo, dict) else repo
        url = re.sub(r"^git\+|\.git$", "", url or "").replace("git://", "https://")
        if url and not url.startswith("http"):
            url = "https://github.com/" + url.removeprefix("github:")
        name = key.split("node_modules/")[-1]
        yield {
            "name": name,
            "version": entry["version"],
            "kind": "js",
            "license": manifest.get("license") or "see the license file",
            "url": url or f"https://www.npmjs.com/package/{name}",
            "files": license_files(folder),
        }


# Not packages: code in DCMM that follows theirs (see the file named here).
WRITTEN_AFTER = [
    # crates/dcmm-core/src/meshopt.rs
    {"name": "meshoptimizer", "version": "vertex and index codec", "kind": "code", "license": "MIT", "url": "https://github.com/zeux/meshoptimizer"},
    # crates/dcmm-core/src/kv3.rs, mesh.rs, texture.rs, material.rs
    {"name": "ValveResourceFormat", "version": "models, materials and textures", "kind": "code", "license": "MIT", "url": "https://github.com/ValveResourceFormat/ValveResourceFormat"},
]


def written_after():
    for entry in WRITTEN_AFTER:
        yield {**entry, "files": [os.path.join(ROOT, "licenses", entry["name"] + ".txt")]}


def collect():
    texts, index, packages = [], {}, []
    for package in list(rust_packages()) + list(js_packages()) + list(written_after()):
        numbers = []
        for path in package.pop("files"):
            text = read(path)
            if text and text not in index:
                index[text] = len(texts)
                texts.append(text)
            if text and index[text] not in numbers:
                numbers.append(index[text])
        package["texts"] = numbers
        packages.append(package)
    return {"packages": packages, "texts": texts}


def main():
    wanted = json.dumps(collect(), ensure_ascii=False, separators=(",", ":")) + "\n"
    if "--check" in sys.argv:
        current = open(OUT, encoding="utf-8").read() if os.path.exists(OUT) else ""
        if current != wanted:
            sys.exit("src/assets/third-party.json is out of date: run python3 scripts/third-party.py")
        print("third-party.json is up to date")
        return
    with open(OUT, "w", encoding="utf-8") as f:
        f.write(wanted)
    data = json.loads(wanted)
    without = [p["name"] for p in data["packages"] if not p["texts"]]
    print(f"{len(data['packages'])} packages, {len(data['texts'])} license texts, {len(wanted) // 1024} KB")
    print(f"{len(without)} without a license file of their own: {', '.join(without[:12])}{' ...' if len(without) > 12 else ''}")


if __name__ == "__main__":
    main()
