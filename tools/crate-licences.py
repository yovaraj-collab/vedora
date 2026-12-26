#!/usr/bin/env python3
"""Writes the licences of every Rust crate Vedora is built with into viewer/licences.md, after the
marker below. Run it after changing a dependency: python3 tools/crate-licences.py"""

import json
import pathlib
import re
import subprocess
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = ROOT / "viewer/licences.md"
MARK = "<!-- crates -->"
TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc",
           "aarch64-linux-android", "armv7-linux-androideabi", "x86_64-linux-android"]
# Where a crate offers a choice, the first of these it offers is the one taken
CHOICE = ["MIT", "Apache-2.0", "Zlib", "BSD-3-Clause", "BSD-2-Clause", "ISC"]


def shipped():
    """Every crate linked into the app on some platform. Build tools are not in it."""
    keys = set()
    for target in TARGETS:
        tree = subprocess.run(
            ["cargo", "tree", "-p", "vedora", "--target", target, "-e", "normal", "--prefix", "none", "--format", "{p}"],
            cwd=ROOT, capture_output=True, text=True, check=True).stdout
        keys |= {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=ROOT,
                                     capture_output=True, text=True, check=True).stdout)
    return sorted((p for p in meta["packages"] if p["source"] and (p["name"], "v" + p["version"]) in keys),
                  key=lambda p: (p["name"], p["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    found = [f for f in folder.iterdir()
             if f.is_file() and re.match(r"(licen[cs]e|copying|notice|copyright|unlicense)", f.name, re.I)]
    named = {f.name.upper(): f for f in found}
    offered = re.split(r"\s+OR\s+|/", package["license"] or "")
    if len(offered) > 1:
        for choice in CHOICE:
            if choice in offered:
                key = choice.split("-")[0].upper()
                chosen = [f for name, f in named.items() if key in name or name.startswith(("NOTICE", "COPYRIGHT"))]
                if chosen:
                    found = chosen
                break
    return [f.read_text("utf-8", "replace").strip() for f in found]


def main():
    crates = shipped()
    by_text, bare = defaultdict(list), []
    for p in crates:
        name = f"{p['name']} {p['version']}"
        got = texts(p)
        if not got:
            bare.append((name, p))
        for text in got:
            # The same words set in other lines are the same licence
            by_text[" ".join(text.split())].append((name, text))

    out = [MARK, "", "## Rust crates", "",
           "Everything under Vedora's own code: the window (Tauri), the archives and the pictures. Where a crate offers",
           "a choice of licences, the MIT licence is taken if it is among them. The source of each, unchanged, is at",
           "crates.io under its name.", "",
           "| Crate | Licence |", "| --- | --- |"]
    out += [f"| {p['name']} {p['version']} | {p['license'] or 'see below'} |" for p in crates]
    if bare:
        out += ["", "These crates carry no copy of their licence, which is the one named above, and are credited to:", ""]
        out += [f"- {name}: {', '.join(re.sub(r' *<[^>]*>', '', a) for a in p['authors']) or p['repository']}" for name, p in bare]
    for uses in sorted(by_text.values(), key=lambda u: u[0][0]):
        out += ["", "### " + ", ".join(sorted({name for name, _ in uses})), "", "```text", uses[0][1].replace("```", "'''"), "```"]
    page = PAGE.read_text("utf-8").split(MARK)[0].rstrip()
    PAGE.write_text(page + "\n\n" + "\n".join(out) + "\n", "utf-8")
    print(f"{len(crates)} crates, {len(by_text)} licence texts, {len(bare)} without one")


main()
