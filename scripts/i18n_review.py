"""Run via visual_refresh.py OUT BINARY combined|narrow --i18n on macOS."""

import subprocess
import time

from measure import wait_for
import multi_review


def review(app, log, probe, out, mode, cmd, shot):
    path = log.parent / "config.toml"
    for language in ("en", "zh-CN"):
        path.write_text(f'tray=[]\n[appearance]\nlanguage="{language}"\n')
        time.sleep(0.5)
        cmd("show")
        cmd("app-light")
        shot(language + "-light", "hover 165 22")
        rss = subprocess.check_output(["ps", "-p", str(app.pid), "-o", "rss="])
        print(language, "RSS KiB", int(rss), flush=True)
        cmd("app-dark")
        shot(language + "-dark", "hover 165 22")
        shot(language + "-quota", "hover 167 289")
        for key in (
            "sys-core", "gpu-local", "@memory", "@disk", "@network",
            "antigravity-subscription", "codex-subscription", "claude-subscription",
        ):
            cmd("detail " + key)
            shot(language + "-" + key, "hover 205 156")
            if key == "claude-subscription":
                shot(language + "-profile", "click 110 275")
            cmd("show")
        cmd("settings")
        shot(language + "-settings", "click 58 56")
        shot(language + "-overview", "click 155 56")
        shot(language + "-general", "click 270 56")
        cmd("show")

    keys = [
        "sys-core", "gpu-local", "@memory", "@network", "@disk",
        "codex-subscription", "@agy-a:Gemini Models · 5h",
    ]
    for i, key in enumerate(keys):
        assert cmd("pin " + key)["tray"] == keys[:i + 1]
    cmd("settings")
    for language, x in [("en", 254), ("zh-CN", 157)]:
        cmd("click 265 55")
        saved = cmd(f"click {x} 127")
        assert saved["appearance"]["language"] == language and saved["tray"] == keys
        shot(language + "-pins", "click 58 56")
        multi_review.capture(log, out, mode, cmd, language + "-tray")
    cmd("click 265 55")
    edit = "click 264 295" if mode == "narrow" else "click 294 295"
    cmd(edit)
    shot("zh-CN-form", "field 0 Demo 示例")
    path.write_text(path.read_text().replace("zh-CN", "en"))
    shot("en-form", "hover 150 21")
    cmd("status-click")
    shot("back")
    cmd("settings")
    cmd("click 260 55")
    shot("resume", edit)
    cmd("status-click")
    cmd("status-click")
    wait_for(app, log, "Closed")
    cmd("status-click")
    wait_for(app, log, "Local status hit true", 4)
    shot("reopened")
    path.write_text(path.read_text().replace('"en"', '"zh-CN"'))
    time.sleep(0.5)
    multi_review.menu(app, log, probe, out)
    (out / "right-menu.png").rename(out / (mode + "-right-menu.png"))
