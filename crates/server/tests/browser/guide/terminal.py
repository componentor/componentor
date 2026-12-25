"""Runs a program in a terminal of its own, with what comes in here as its keyboard. Python's own `pty.spawn` waits for
the keyboard to end, in some versions also after the program is gone."""
import os
import pty
import select
import sys

program, screen = pty.fork()
if program == 0:
    os.execvp(sys.argv[1], sys.argv[1:])
open_ones = [screen, 0]
while screen in open_ones:
    for one in select.select(open_ones, [], [])[0]:
        try:
            data = os.read(one, 65536)
        except OSError:
            # What Linux says when the program is gone.
            data = b""
        if not data:
            open_ones.remove(one)
        else:
            os.write(1 if one == screen else screen, data)
status = os.waitpid(program, 0)[1]
sys.exit(os.WEXITSTATUS(status) if os.WIFEXITED(status) else 1)
