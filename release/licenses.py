#!/usr/bin/env python3
"""Write the licenses of everything that is built into the program, as those licenses ask.

    licenses.py <file> <target>...

It runs from the repository, and asks cargo what the program for those targets is built from. Only what ends up in the
program counts: not what builds or tests it. It works with Python 3.6, which old systems have.
"""

import json
import os
import re
import subprocess
import sys

PROGRAM = "componentor-server"
# What crates/server/build.rs builds for WebAssembly and puts inside the program.
INSIDE = (
    "componentor-platform-browser",
    "componentor-email-plugin",
    "componentor-forms-plugin",
    "componentor-shop-plugin",
    "componentor-stripe-plugin",
)
WASM = "wasm32-unknown-unknown"
NAMES = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.IGNORECASE)
WITHOUT_TEXT = """These come without the text of their license. Its name, above, is what their authors have declared. The texts:

Apache-2.0      https://www.apache.org/licenses/LICENSE-2.0
BSD-3-Clause    https://opensource.org/license/bsd-3-clause
MIT             https://opensource.org/license/mit
MPL-2.0         https://www.mozilla.org/MPL/2.0/"""
TOP = """Componentor is built with the work of many others. These are their licenses.

The source code of each is at https://crates.io/crates/<name>/<version>, and we have changed none of it. Laravel for
Rust is the exception: its source code comes with ours."""


def packages(target, programs=(PROGRAM,)):
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    about = json.loads(subprocess.check_output(command).decode("utf-8"))
    known = {package["id"]: package for package in about["packages"]}
    needs = {node["id"]: node["deps"] for node in about["resolve"]["nodes"]}
    start = [key for key, package in known.items() if package["name"] in programs and package["source"] is None]
    if len(start) != len(programs):
        sys.exit("Not all of these are here: " + ", ".join(programs))
    seen, waiting = set(), list(start)
    while waiting:
        one = waiting.pop()
        if one in seen:
            continue
        seen.add(one)
        for need in needs[one]:
            # `None` is what the program itself uses. The others are "build" and "dev".
            if any(kind["kind"] is None for kind in need["dep_kinds"]):
                waiting.append(need["pkg"])
    # Our own have the license of the program, which lies beside this file.
    root = about["workspace_root"] + os.sep
    vendored = os.path.join(about["workspace_root"], "vendor") + os.sep
    found = [known[key] for key in seen]
    return [one for one in found if not one["manifest_path"].startswith(root) or one["manifest_path"].startswith(vendored)]


def texts(package):
    """The license files of a package. One from a repository with many has them above its own folder."""
    folder = os.path.dirname(package["manifest_path"])
    while True:
        names = sorted(name for name in os.listdir(folder) if NAMES.match(name) and not name.endswith((".rs", ".toml")))
        names = [name for name in names if os.path.isfile(os.path.join(folder, name))]
        if names or package["source"] is not None or os.path.dirname(folder).endswith("vendor"):
            break
        folder = os.path.dirname(folder)
    if package.get("license_file"):
        named = os.path.normpath(os.path.join(os.path.dirname(package["manifest_path"]), package["license_file"]))
        if os.path.isfile(named) and os.path.basename(named) not in names:
            with open(named, encoding="utf-8", errors="replace") as file:
                yield file.read().strip()
    for name in names:
        with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as file:
            yield file.read().strip()


def main():
    to, targets = sys.argv[1], sys.argv[2:]
    # The same text once, with all that have it. Two that differ only in their spaces are the same.
    by_text = {}
    undeclared = []
    built = [one for target in targets for one in packages(target)] + packages(WASM, INSIDE)
    for package in {one["id"]: one for one in built}.values():
        name = "{name} {version}".format(**package)
        if not package["license"] and not package.get("license_file"):
            undeclared.append(name)
        found = list(texts(package)) or [WITHOUT_TEXT]
        for text in found:
            users = by_text.setdefault(" ".join(text.split()), (text, set()))[1]
            users.add("{}  ({})".format(name, package["license"] or "see below"))
    if undeclared:
        sys.exit("No license: " + ", ".join(sorted(undeclared)))
    parts = [TOP]
    for text, users in sorted(by_text.values(), key=lambda one: (-len(one[1]), sorted(one[1]))):
        parts.append("=" * 80 + "\n" + "\n".join(sorted(users)) + "\n" + "=" * 80 + "\n\n" + text)
    with open(to, "w", encoding="utf-8") as file:
        file.write("\n\n\n".join(parts) + "\n")


main()
