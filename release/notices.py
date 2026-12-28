#!/usr/bin/env python3
"""Write everything that must follow along with the program and the image, as files in one folder.

    release/notices.py <folder> <target>...

    componentor.txt       our own license
    others.txt            the packages that the program is built from (release/licenses.py)
    missing.txt           the texts for packages that come without one
    c-code.txt            code in other languages inside those packages, with licenses of its own
    libwebp.txt           Google's library that writes pictures
    instrument-sans.txt   the font of the dashboard
    common-passwords.txt  the list of passwords that everyone tries first

It fails when a package has no license, or no text that we know of. It works with Python 3.6, which old systems have.
"""

import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
LINE = "=" * 80
# How release/licenses.py begins, for packages without a text.
WITHOUT_TEXT = "These come without the text of their license."
COPIES = {
    "componentor.txt": "LICENSE",
    "libwebp.txt": "crates/pictures/LICENSE-libwebp.txt",
    "instrument-sans.txt": "crates/server/public/fonts/OFL.txt",
    "common-passwords.txt": "crates/server/src/people/passwords/LICENSE-common.txt",
    "missing.txt": "release/missing-licenses.txt",
}


def parts(path):
    """The names in each part of a file, and its text."""
    with open(path, encoding="utf-8") as file:
        pieces = file.read().split(LINE + "\n")
    for names, text in zip(pieces[1::2], pieces[2::2]):
        yield {line.split(" ")[0] for line in names.split("\n") if line}, text.strip()


def inside(targets):
    """The licenses deeper inside the packages with code in C and assembly, which others.txt doesn't have."""
    found = {}
    for target in targets:
        command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
        for package in json.loads(subprocess.check_output(command, cwd=ROOT).decode("utf-8"))["packages"]:
            if package["name"] not in ("aws-lc-sys", "ring", "libsqlite3-sys"):
                continue
            top = os.path.dirname(package["manifest_path"])
            for at, _, files in os.walk(top):
                for name in files:
                    if at != top and name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                        path = os.path.join(at, name)
                        with open(path, encoding="utf-8", errors="replace") as file:
                            found["{} {}/{}".format(package["name"], package["version"], os.path.relpath(path, top))] = file.read()
    return found


def main():
    to, targets = sys.argv[1], sys.argv[2:]
    if not targets:
        sys.exit("For which targets? Such as aarch64-apple-darwin.")
    os.makedirs(to, exist_ok=True)
    for name, source in COPIES.items():
        shutil.copyfile(os.path.join(ROOT, source), os.path.join(to, name))
    others = os.path.join(to, "others.txt")
    subprocess.check_call([sys.executable, "-I", os.path.join(HERE, "licenses.py"), others] + targets, cwd=ROOT)

    without = set()
    for names, text in parts(others):
        if text.startswith(WITHOUT_TEXT):
            without |= names
    known = set()
    for names, _ in parts(os.path.join(HERE, "missing-licenses.txt")):
        known |= names
    if without - known:
        sys.exit("Add the license of these to release/missing-licenses.txt: " + ", ".join(sorted(without - known)))

    with open(os.path.join(to, "c-code.txt"), "w", encoding="utf-8") as file:
        file.write("Code from others inside aws-lc-sys and ring, with licenses of its own. SQLite is in the public domain.\n")
        for path, text in sorted(inside(targets).items()):
            file.write("\n\n{0}\n{1}\n{0}\n\n{2}\n".format(LINE, path, text.strip()))


main()
