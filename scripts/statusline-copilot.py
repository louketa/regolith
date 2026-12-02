#!/usr/bin/env python3
"""Statusline do GitHub Copilot CLI; reutiliza a linha de contexto do Regolith."""

import json
import os
import subprocess
import sys
from pathlib import Path


def first(data, *keys):
    for key in keys:
        value = data.get(key)
        if value not in (None, ""):
            return value
    return None


def context_fields(data):
    """Read context fields across Copilot CLI payload versions."""
    candidates = [data]
    for key in ("context_window", "contextWindow", "context", "usage"):
        value = data.get(key)
        if isinstance(value, dict):
            candidates.append(value)
            for nested in value.values():
                if isinstance(nested, dict):
                    candidates.append(nested)

    result = {}
    for candidate in candidates:
        pct = first(candidate, "used_percentage", "usedPercentage", "percentage")
        size = first(candidate, "context_window_size", "contextWindowSize", "window_size")
        used = first(candidate, "used_tokens", "usedTokens", "tokens_used")
        if pct is not None:
            result["used_percentage"] = pct
        if size is not None:
            result["context_window_size"] = size
        if used is not None:
            result["current_usage"] = {"input_tokens": used}
    return result


def main():
    try:
        data = json.loads(sys.stdin.read() or "{}")
    except (ValueError, TypeError):
        data = {}
    if not isinstance(data, dict):
        data = {}

    cwd = first(data, "cwd", "current_dir", "workingDirectory", "workspacePath")
    workspace = data.get("workspace")
    if not cwd and isinstance(workspace, dict):
        cwd = first(workspace, "cwd", "current_dir", "path")
    cwd = cwd or os.getcwd()

    model = data.get("model")
    if isinstance(model, dict):
        model = first(model, "display_name", "displayName", "name", "id")

    payload = {
        "session_id": first(data, "session_id", "sessionId", "id") or "copilot",
        "cwd": cwd,
        "workspace": {"current_dir": cwd},
        "model": {"display_name": model or ""},
        "context_window": context_fields(data),
    }

    home = Path.home()
    script = home / ".claude/scripts/statusline-dev.sh"
    second = ""
    if script.is_file():
        env = os.environ.copy()
        env.pop("TMUX_PANE", None)
        env["CLAUDE_CONFIG_DIR"] = str(home / ".claude")
        try:
            run = subprocess.run(
                ["bash", str(script)],
                input=json.dumps(payload),
                capture_output=True,
                text=True,
                timeout=5,
                env=env,
                check=False,
            )
            if run.returncode == 0:
                second = run.stdout.strip().replace("\x1f", "  │  ")
        except (OSError, subprocess.SubprocessError):
            pass

    model_text = f"  │  modelo: {model}" if model else ""
    print(f"\033[1;30;46m COPILOT \033[0m perfil: copilot{model_text}")
    if second:
        print(second)
    else:
        print(f"\033[36m{Path(cwd).name}\033[0m")


if __name__ == "__main__":
    main()
