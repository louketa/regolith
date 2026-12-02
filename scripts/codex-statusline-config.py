#!/usr/bin/env python3
"""Select the Regolith MCP provider in Codex's user-level TUI configuration."""

import os
import re
import shutil
import sys
import time
from pathlib import Path


PROVIDER = 'status_line_provider = { server = "regolith-statusline", tool = "statusline" }'
TUI_HEADER = re.compile(r"(?m)^\[tui\][ \t]*$")
TABLE_HEADER = re.compile(r"(?m)^\[[^\]\n]+\][ \t]*$")
PROVIDER_LINE = re.compile(r"(?m)^[ \t]*status_line_provider[ \t]*=.*$")


def select_provider(text):
    match = TUI_HEADER.search(text)
    if not match:
        suffix = "" if not text or text.endswith("\n") else "\n"
        return text + suffix + "\n[tui]\n" + PROVIDER + "\n"

    end_match = TABLE_HEADER.search(text, match.end())
    end = end_match.start() if end_match else len(text)
    section = text[match.end():end]
    if PROVIDER_LINE.search(section):
        section = PROVIDER_LINE.sub(PROVIDER, section, count=1)
    else:
        section = section.rstrip("\r\n") + "\n" + PROVIDER + "\n"
    return text[:match.end()] + section + text[end:]


def main():
    path = Path(sys.argv[1]).expanduser()
    try:
        original = path.read_text()
    except FileNotFoundError:
        original = ""

    updated = select_provider(original)
    if updated == original:
        return

    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        stamp = time.strftime("%Y%m%d-%H%M%S")
        shutil.copy2(path, path.with_name(path.name + ".bak-" + stamp))
        mode = path.stat().st_mode & 0o777
    else:
        mode = 0o600

    tmp = path.with_name(path.name + ".new")
    tmp.write_text(updated)
    os.chmod(tmp, mode)
    os.replace(tmp, path)


if __name__ == "__main__":
    main()
