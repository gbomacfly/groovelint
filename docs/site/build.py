#!/usr/bin/env python3
"""Builds the documentation website from README, guide and changelog.

Needs mdBook in the PATH:  docs/site/build.py target/site
English is at the top, German below /de/. Fails if a link leads nowhere.
"""
import html
import os
import re
import shutil
import subprocess
import sys
import urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPO = "https://github.com/gbomacfly/groovelint"
BOOKS = {
    "en": dict(
        name="groovelint",
        readme="README.md",
        guide="docs/GUIDE.md",
        overview="Overview",
        skip=["Security", "Development", "License"],
        parts=("Setting up", "User guide", "More"),
        more=[("All tags", "docs/TAGS.md"), ("Roadmap", "docs/ROADMAP.md"), ("Contributing", "CONTRIBUTING.md"), ("Translating", "docs/TRANSLATING.md"), ("Accessibility", "ACCESSIBILITY.md"),
              ("Security", "SECURITY.md"), ("Changelog", "CHANGELOG.md")],
    ),
    "de": dict(
        name="groovelint",
        readme="README.de.md",
        guide="docs/GUIDE.de.md",
        overview="Überblick",
        skip=["Sicherheit", "Entwicklung", "Lizenz"],
        parts=("Einrichten", "Anleitung", "Mehr"),
        more=[("Alle Tags", "docs/TAGS.de.md"), ("Roadmap", "docs/ROADMAP.de.md"), ("Mitmachen", "CONTRIBUTING.de.md"), ("Übersetzen", "docs/TRANSLATING.de.md"),
              ("Barrierefreiheit", "ACCESSIBILITY.de.md"), ("Sicherheit", "SECURITY.de.md"), ("Changelog", "CHANGELOG.de.md")],
    ),
}


def slug(text):
    """The anchor of a heading, as on GitHub."""
    text = re.sub(r"[`*\[\]]|\([^)]*\)$", "", text).strip().lower()
    return re.sub(r"[^\w\- ]", "", text).replace(" ", "-")


def outside_code(text, change):
    parts = re.split(r"(^```.*?^```$)", text, flags=re.S | re.M)
    return "".join(p if i % 2 else change(p) for i, p in enumerate(parts))


def without_choice(text):
    """The choice of the language at the top belongs to GitHub, the website has its own."""
    return re.sub(r"^(\*\*English\*\* · \[Deutsch\]|\[English\]).*\n\n", "", text, count=1, flags=re.M)


def same_versions():
    """Every version has to be in both changelogs, with the same issues."""
    def of(file):
        text = (ROOT / file).read_text()
        parts = re.split(r"^## \[([^]]+)\]", text, flags=re.M)[1:]
        return {v: sorted(re.findall(r"#\d+", t)) for v, t in zip(parts[::2], parts[1::2])}
    en, de = of("CHANGELOG.md"), of("CHANGELOG.de.md")
    bad = [v for v in {**en, **de} if en.get(v) != de.get(v)]
    if bad:
        sys.exit("CHANGELOG.md and CHANGELOG.de.md differ in: " + ", ".join(bad))


def sections(text):
    """The text before the first "## ", then title and text of each."""
    head, out, code = [], [], False
    for line in text.splitlines():
        if line.startswith("```"):
            code = not code
        if line.startswith("## ") and not code:
            out.append((line[3:].strip(), []))
        else:
            (out[-1][1] if out else head).append(line)
    return "\n".join(head), [(t, "\n".join(b)) for t, b in out]


def book(code, b, out):
    work = out.parent / f"{out.name}-src" / code
    shutil.rmtree(work, ignore_errors=True)
    src = work / "src"
    src.mkdir(parents=True)
    shutil.copytree(ROOT / "docs/images", src / "images")

    chapters = {}  # source file and anchor -> page
    pages = []  # page, source file, text
    titles = {}

    def add(page, file, title, text, anchor=None):
        chapters.setdefault((file, anchor or ""), page)
        code_block = False
        for line in text.splitlines():
            if line.startswith("```"):
                code_block = not code_block
            m = None if code_block else re.match(r"#+ (.*)", line)
            if m:
                chapters[(file, slug(m[1]))] = f"{page}#{slug(m[1])}"
        if anchor:
            chapters[(file, anchor)] = page
        pages.append((page, file, text))
        titles[page] = title

    toc = [[], [], []]
    head, all_sections = sections((ROOT / b["readme"]).read_text())
    # badges and the choice of the language belong to GitHub
    head = "\n".join(l for l in head.splitlines() if not l.startswith("[![") and "](README" not in l)
    add("index.md", b["readme"], b["overview"], head)
    for title, text in all_sections:
        if title in b["skip"]:
            continue
        page = f"setup-{slug(title)}.md"
        add(page, b["readme"], title, f"# {title}\n{promote(text)}", slug(title))
        toc[0].append(page)
    _, all_sections = sections((ROOT / b["guide"]).read_text())
    chapters[(b["guide"], "")] = f"{slug(all_sections[0][0])}.md"
    for title, text in all_sections:
        page = f"{slug(title)}.md"
        add(page, b["guide"], title, f"# {title}\n{promote(text)}", slug(title))
        toc[1].append(page)
    for title, file in b["more"]:
        page = f"{Path(file).stem.split('.')[0].lower()}.md"
        add(page, file, title, without_choice((ROOT / file).read_text()))
        toc[2].append(page)

    for page, file, text in pages:
        def link(m):
            to = m[2]
            if re.match(r"[a-z]+:", to):
                return m[0]
            path, _, anchor = to.partition("#")
            path = os.path.normpath(Path(file).parent / path) if path else file
            if path.startswith("docs/images/"):
                return m[1] + path.removeprefix("docs/") + m[3]
            found = chapters.get((path, urllib.parse.unquote(anchor)))
            if found is None and anchor and (path, "") in chapters:
                sys.exit(f"{file}: no heading for {to}")
            if found is None:
                assert (ROOT / path).exists(), f"{file}: {to} does not exist"
                kind = "tree" if (ROOT / path).is_dir() else "blob"
                found = f"{REPO}/{kind}/main/{path}" + (f"#{anchor}" if anchor else "")
            return m[1] + found + m[3]

        def change(part):
            part = re.sub(r"(\]\()([^)\s]+)(\))", link, part)
            return re.sub(r'((?:src|srcset|href)=")([^"]+)(")', link, part)

        (src / page).write_text(outside_code(text, change))

    lines = ["# Summary", "", f"[{b['overview']}](index.md)"]
    for part, names in zip(b["parts"], toc):
        lines += ["", f"# {part}", ""] + [f"- [{titles[p]}]({p})" for p in names]
    (src / "SUMMARY.md").write_text("\n".join(lines) + "\n")

    here = Path(__file__).parent
    for f in ("site.css", "site.js"):
        shutil.copy(here / f, work / f)
    base = "/groovelint/" if code == "en" else f"/groovelint/{code}/"
    (work / "book.toml").write_text(f"""[book]
title = "{b['name']}"
language = "{code}"

[output.html]
site-url = "{base}"
git-repository-url = "{REPO}"
additional-css = ["site.css"]
additional-js = ["site.js"]
""")
    subprocess.run(["mdbook", "build", str(work), "--dest-dir", str(out if code == "en" else out / code)], check=True)


def promote(text):
    """The sections of a chapter move up one level with it."""
    return outside_code(text, lambda p: re.sub(r"^#(#+ )", r"\1", p, flags=re.M))


def check(out):
    """All links within the site, with their anchors."""
    ids, bad = {}, []

    def anchors(file):
        if file not in ids:
            ids[file] = set(re.findall(r'id="([^"]+)"', file.read_text()))
        return ids[file]

    files = [f for f in out.rglob("*.html") if f.name not in ("404.html", "print.html", "toc.html")]
    for file in files:
        for to in re.findall(r'(?:href|src)="([^"]+)"', file.read_text()):
            to = html.unescape(to)
            if re.match(r"[a-z]+:|//", to):
                continue
            path, _, anchor = to.partition("#")
            target = (file.parent / urllib.parse.unquote(path)).resolve() if path else file
            if target.is_dir():
                target /= "index.html"
            if not target.exists():
                bad.append(f"{file.relative_to(out)}: {to}")
            elif anchor and target.suffix == ".html" and urllib.parse.unquote(anchor) not in anchors(target):
                bad.append(f"{file.relative_to(out)}: {to}")
    if bad:
        sys.exit("links that lead nowhere:\n" + "\n".join(sorted(set(bad))))
    print(f"{len(files)} pages, all links fit")


def main():
    same_versions()
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "target/site").resolve()
    shutil.rmtree(out, ignore_errors=True)
    for code, b in BOOKS.items():
        book(code, b, out)
    check(out)


main()
