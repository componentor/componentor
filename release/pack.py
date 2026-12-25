#!/usr/bin/env python3
"""Pack a folder into a .tar.gz that is the same each time: without who packed it, and with one time for all files.

    pack.py <folder> <name inside> <seconds since 1970> <file>
"""

import gzip
import os
import sys
import tarfile


def main():
    folder, name, time, to = sys.argv[1:]
    paths = [folder]
    for at, folders, files in os.walk(folder):
        paths += [os.path.join(at, one) for one in folders + files]
    with open(to, "wb") as file, gzip.GzipFile(filename="", mode="wb", fileobj=file, mtime=int(time)) as packed:
        with tarfile.open(mode="w", fileobj=packed, format=tarfile.USTAR_FORMAT) as archive:
            for path in sorted(paths):
                entry = archive.gettarinfo(path, os.path.normpath(os.path.join(name, os.path.relpath(path, folder))))
                entry.uid = entry.gid = 0
                entry.uname = entry.gname = ""
                entry.mtime = int(time)
                is_program = entry.isdir() or os.path.basename(path) == "componentor-server"
                entry.mode = 0o755 if is_program else 0o644
                if entry.isfile():
                    with open(path, "rb") as content:
                        archive.addfile(entry, content)
                else:
                    archive.addfile(entry)


main()
