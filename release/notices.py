#!/usr/bin/env python3
"""Writes the notices of what the apps contain that someone else wrote, from what is installed now.

    python3 -I release/notices.py <output file>

release/app.conf says what is built: `crates` as manifest:package pairs, and `targets`. With NOTICES
set to a file that this script wrote before, it only copies that one.
"""
import html
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys

ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "Unlicense", "Unicode-3.0", "OFL-1.1"}
# Words that only the text of a licence has, and no note that names it. Also of some not allowed, so
# that their files are known where a crate offers another one.
MARKS = {
    "MIT": "to deal in the software without restriction",
    "Apache-2.0": "terms and conditions for use, reproduction, and distribution",
    "BSD-2-Clause": "redistribution and use in source and binary forms",
    "BSD-3-Clause": "endorse or promote products derived",
    "0BSD": "with or without fee is hereby granted.",
    "Zlib": "provided 'as-is'",
    "Unlicense": "free and unencumbered software",
    "Unicode-3.0": "unicode license",
    "OFL-1.1": "sil open font license",
}
NAMES = re.compile(r"(?i)(licen[cs]e|copying|unlicense|notice|copyright|ofl)|.*-licen[cs]e")
NOTICE = re.compile(r"(?i)notice|copyright")
# In the standard library, but left out of Rust's own notices.
UNLISTED = {"addr2line": "Apache-2.0 OR MIT"}
# Parts of the standard library's build that no program contains, or that are the Rust project's own.
OWN = re.compile(
    r"(std|core|alloc|sysroot|test|getopts|proc_macro|unwind|std_detect|compiler_builtins|"
    r"profiler_builtins|rustc_literal_escaper|panic_\w+|rustc_std_workspace_\w+)$"
)


def fail(message):
    sys.exit(f"notices: {message}")


def run(*command):
    return subprocess.check_output(command, text=True)


def settings(repo):
    values = {}
    for line in (repo / "release/app.conf").read_text().splitlines():
        for word in shlex.split(line, comments=True):
            key, _, value = word.partition("=")
            values[key] = value
    return values


def built_crates(repo, crates, targets):
    """The other people's crates linked into a program: normal dependencies, no macros."""
    found = {}
    for pair in crates:
        manifest, root = pair.split(":")
        for target in targets:
            meta = json.loads(run(
                "cargo", "metadata", "--format-version", "1", "--locked",
                "--filter-platform", target, "--manifest-path", str(repo / manifest),
            ))
            packages = {p["id"]: p for p in meta["packages"]}
            nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
            todo = [i for i, p in packages.items() if p["name"] == root and not p["source"]]
            if not todo:
                fail(f"{manifest} has no package {root}")
            seen = set()
            while todo:
                crate = todo.pop()
                if crate in seen or any("proc-macro" in t["kind"] for t in packages[crate]["targets"]):
                    continue
                seen.add(crate)
                if packages[crate]["source"]:
                    found[crate] = packages[crate]
                todo += [
                    d["pkg"] for d in nodes[crate]["deps"]
                    if any(k["kind"] is None for k in d["dep_kinds"])
                ]
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def choices(expression):
    """A licence expression as the sets of licences that each satisfy it."""
    words = re.findall(r"\(|\)|[^\s()/]+|/", expression or "")

    def either():
        sets = both()
        while words and words[0] in ("OR", "/"):
            words.pop(0)
            sets += both()
        return sets

    def both():
        sets = one()
        while words and words[0] == "AND":
            words.pop(0)
            right = one()
            sets = [a | b for a in sets for b in right]
        return sets

    def one():
        word = words.pop(0)
        if word == "(":
            sets = either()
            words.pop(0)
            return sets
        if words and words[0] == "WITH":
            words.pop(0)
            word += " WITH " + words.pop(0)
        return [frozenset([word])]

    return either() if words else []


def licences_in(text):
    plain = " ".join(text.lower().replace(",", ", ").split())
    found = {name for name, mark in MARKS.items() if mark in plain}
    # The longer one has all of the shorter one.
    return found - {"BSD-2-Clause"} if "BSD-3-Clause" in found else found


def points_to(text, licences):
    """Whether a text without a licence in it only says which of these apply. A guess: it is shorter
    than any licence and names one."""
    names = "|".join(re.escape(l.split("-")[0]) for l in licences)
    return len(text) < 400 and bool(re.search(rf"(?i)\b({names})\b", text))


def licence_files(crate):
    """(name, text, licences) of the files beside a crate, and at the top of its git repository."""
    folder = pathlib.Path(crate["manifest_path"]).parent
    folders = [folder, folder / "assets"]
    if crate["source"].startswith("git+"):
        top = next((p for p in [folder, *folder.parents] if (p / ".cargo-ok").exists()), folder)
        folders.append(top)
    files = []
    for place in dict.fromkeys(folders):
        for path in sorted(place.glob("*")):
            if path.is_file() and NAMES.match(path.name) and path.suffix != ".rs":
                text = path.read_text(errors="replace")
                files.append((path.name, text, licences_in(text)))
    return files


def pick(name, expression, files, standard_apache):
    """The texts to reproduce for one crate: all its files but the licences it offers beside the one
    taken, which is MIT where there is a choice."""
    options = choices(expression)
    allowed = [c for c in options if c <= ALLOWED]
    if not allowed:
        fail(f"{name} has a licence that isn't allowed: {expression}")
    offered = frozenset().union(*options)
    for file, text, inside in files:
        if inside - offered - ALLOWED:
            fail(f"{name} has a licence that isn't allowed in {file}: {', '.join(sorted(inside - offered - ALLOWED))}")
        if not inside and not NOTICE.match(file) and not points_to(text, offered):
            fail(f"{name} has an unknown licence in {file}: read it, then add it to MARKS")
    found = {l for _, _, inside in files for l in inside}
    for licences in sorted(allowed, key=lambda c: ("MIT" not in c, len(c), sorted(c))):
        # Apache's is the only text that names nobody, so that one copy serves every crate.
        if licences - found <= {"Apache-2.0"}:
            unused = offered - licences
            texts = [(f, t) for f, t, inside in files if not inside or NOTICE.match(f) or inside - unused]
            if "Apache-2.0" not in found and "Apache-2.0" in licences:
                texts.append(("Apache-2.0.txt", standard_apache))
            return texts
    fail(f"{name} has no licence text for {expression}")


def std_crates(sysroot, targets):
    libraries = {t: list((sysroot / "lib/rustlib" / t).glob("lib/lib*.rlib")) for t in targets}
    missing = " ".join(t for t, paths in libraries.items() if not paths)
    if missing:
        fail(f"a standard library isn't installed: rustup target add {missing}")
    names = {path.name[3:].rsplit("-", 1)[0] for paths in libraries.values() for path in paths}
    return sorted(name for name in names if not OWN.match(name))


def std_notices(targets):
    """The standard library and the crates inside it, from the notices that come with Rust."""
    sysroot = pathlib.Path(run("rustc", "--print", "sysroot").strip())
    docs = sysroot / "share/doc/rust"
    mit = (docs / "licenses/MIT.txt").read_text()
    mit = mit.replace("<year> <copyright holders>", "The Rust Project Developers")
    yield "The Rust standard library", "MIT", mit
    page = (docs / "COPYRIGHT-library.html").read_text()
    sections = {}
    for part in page.split("<h3>")[1:]:
        title = re.match(r"\W*([\w-]+?)-(\d[\w.+-]*)</h3>", part)
        if title:
            sections[title[1].replace("-", "_")] = (title[1], title[2], part)
    apache = (docs / "licenses/Apache-2.0.txt").read_text()
    for name in std_crates(sysroot, targets):
        if name in UNLISTED and name not in sections:
            for file, text in pick(name, UNLISTED[name], [], apache):
                yield f"{name} (in the Rust standard library)", file, text
            continue
        if name not in sections:
            fail(f"Rust's notices don't name {name}, which is in its standard library")
        crate, version, part = sections[name]
        expression = html.unescape(re.search(r"License:</b>\s*([^<]*)</p>", part)[1]).strip()
        files = [
            (f, html.unescape(t))
            for f, t in re.findall(r"<code>([^<]*)</code></summary>\s*<pre>(.*?)</pre>", part, re.S)
        ]
        files = [(f, t, licences_in(t)) for f, t in files]
        for file, text in pick(crate, expression, files, apache):
            yield f"{crate} {version} (in the Rust standard library)", file, text


def rune_notices(crates):
    """What Rune's repository says it took from others, such as cursor pictures."""
    for crate in crates:
        if crate["name"] == "rune":
            for folder in pathlib.Path(crate["manifest_path"]).parents:
                if (folder / ".cargo-ok").exists():
                    path = folder / "THIRD_PARTY_NOTICES.md"
                    if not path.exists():
                        fail("Rune's repository has no THIRD_PARTY_NOTICES.md any more")
                    yield "Rune", path.name, path.read_text()
                    return


def mingw_notices():
    """What mingw-w64 links into a Windows program. GCC's own libraries ask for no notice, by
    their runtime library exception."""
    sysroot = pathlib.Path(run("x86_64-w64-mingw32-gcc", "-print-sysroot").strip())
    runtime = sysroot.parent / "COPYING"
    header = sysroot / "x86_64-w64-mingw32/include/pthread.h"
    for path in (runtime, header):
        if not path.exists():
            fail(f"mingw-w64 has no licence text: {path.name} is missing")
    # Winpthreads has its licence at the head of its header.
    head = header.read_text().split("#ifndef", 1)[0]
    if {"MIT", "BSD-3-Clause"} - licences_in(head.replace("\n *", "\n")):
        fail("pthread.h of mingw-w64 doesn't start with winpthreads' licence")
    yield "mingw-w64 runtime (Windows)", "COPYING", runtime.read_text()
    yield "winpthreads (Windows)", "pthread.h", head


def collect(repo):
    conf = settings(repo)
    targets = conf["targets"].split()
    crates = built_crates(repo, conf["crates"].split(), targets)
    apache = pathlib.Path(run("rustc", "--print", "sysroot").strip())
    apache = (apache / "share/doc/rust/licenses/Apache-2.0.txt").read_text()
    for crate in crates:
        label = f"{crate['name']} {crate['version']}"
        for file, text in pick(label, crate["license"], licence_files(crate), apache):
            yield label, file, text
    yield from rune_notices(crates)
    yield from std_notices(targets)
    if any(t.endswith("windows-gnu") for t in targets):
        yield from mingw_notices()


def main():
    if len(sys.argv) != 2:
        fail("usage: python3 -I release/notices.py <output file>")
    repo = pathlib.Path(__file__).resolve().parent.parent
    out = pathlib.Path(sys.argv[1])
    head = f"{settings(repo)['name']} contains software and fonts by others. Their notices and licences follow."
    if ready := os.environ.get("NOTICES"):
        text = pathlib.Path(ready).read_text()
        if not text.startswith(head):
            fail(f"{ready} doesn't have the notices of this app")
        out.write_text(text)
        print(f"{out.name}: copied from {ready}")
        return
    groups = {}
    for label, file, text in collect(repo):
        text = "\n".join(line.rstrip() for line in text.strip().splitlines())
        if not text:
            fail(f"{label}: {file} is empty")
        users = groups.setdefault(" ".join(text.split()), (text, {}))[1]
        users[label] = None
    parts = [head]
    parts += [f"{'=' * 78}\n{', '.join(users)}\n\n{text}" for text, users in groups.values()]
    out.write_text("\n\n".join(parts) + "\n")
    print(f"{out.name}: {len(groups)} texts, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
