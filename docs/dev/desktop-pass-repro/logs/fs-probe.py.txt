#!/usr/bin/env python3
"""Fullscreen stand-in for the game: logs every key and mouse report it gets.
xterm mouse tracking (1000 press/release, 1006 SGR coords) so a click that
reaches this window is written down with its cell position."""
import os, sys, time, tty, termios, select
log = open(sys.argv[1], "a", buffering=1)
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd)
out = sys.stdout
out.write("\x1b[?1000h\x1b[?1006h\x1b[2J\x1b[H\x1b[44m\x1b[2J")
out.write("\x1b[H STAGE-FS  fullscreen stand-in (keys + clicks logged)\r\n")
out.flush()
log.write(f"{time.time():.3f} start pid={os.getpid()}\n")
try:
    while True:
        r, _, _ = select.select([fd], [], [], 1.0)
        if not r:
            continue
        data = os.read(fd, 1024)
        if not data:
            break
        text = data.decode("latin1")
        kind = "mouse" if "\x1b[<" in text else "key"
        log.write(f"{time.time():.3f} {kind} {text!r}\n")
        out.write(f"{kind} {text!r}\r\n")
        out.flush()
        if data == b"\x11":  # ctrl-q
            break
finally:
    out.write("\x1b[?1000l\x1b[?1006l")
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
