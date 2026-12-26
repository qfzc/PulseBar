"""Sample sRGB colors from actual 2x child-window captures, with recorded ROIs."""

from pathlib import Path
import sys, subprocess, tempfile, csv

out = Path(sys.argv[1]) if len(sys.argv)>1 else Path("dist/local-trial/0.2.10")
rows = []


def lum(c):
    def linear(v):
        x = v / 255
        return x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4

    return sum(k * linear(v) for k, v in zip((0.2126, 0.7152, 0.0722), c))


def load(name):
    global w, h, buf, file
    file = name
    raw = subprocess.check_output([decoder, out / "evidence" / (name + ".png")])
    head, buf = raw.split(b"\n", 1)
    w, h = map(int, head.split())


def sample(box):
    x, y, X, Y = [int(i * 2) for i in box]
    assert 0 <= x < X <= w and 0 <= y < Y <= h, (file, box, w, h)
    colors = []
    for j in range(y, Y):
        for i in range(x, X):
            k = 4 * (j * w + i)
            if buf[k + 3] == 255:
                colors.append(tuple(buf[k : k + 3]))
    return sorted(colors, key=lum)


def test(label, box, bg=None, minimum=4.5):
    colors = sample(box)
    field = sample(bg) if bg else colors
    back = field[len(field) // 2]
    front = (
        colors[-6]
        if file == "tray-dark"
        else (colors[5] if lum(back) > 0.4 else colors[-6])
    )
    lo, hi = sorted((lum(back), lum(front)))
    ratio = (hi + 0.05) / (lo + 0.05)
    rows.append(
        (
            file,
            label,
            box,
            bg or box,
            bytes(front).hex(),
            bytes(back).hex(),
            round(ratio, 3),
            minimum,
            ratio >= minimum,
        )
    )
    if ratio < minimum:
        print("CHECK", rows[-1])


with tempfile.TemporaryDirectory() as t:
    decoder = Path(t) / "srgb"
    subprocess.run(["swiftc", "scripts/srgb.swift", "-o", decoder], check=True)
    if len(sys.argv)>1:
        for theme in ("light","dark"):
            load("combined-"+theme)
            assert (w,h)==(704,916)
            test("low quota", (191,280,225,299))
            test("secondary label", (44,366,88,382))
            test("regular value", (301,280,328,299))
            test("window heading", (156,248,205,267))
            load("combined-settings"+("-light" if theme=="light" else ""))
            test("remove", (208,198,258,218) if (out/"evidence"/"multi-three.png").exists() else (268,196,318,211))
            test("inactive section", (146,51,208,66))
        load("combined-cpu")
        test("pin action", (38,420,141,437))
    for theme in ([] if len(sys.argv)>1 else ["light", "dark"]):
        load("system-" + theme)
        test("wordmark", (47, 18, 135, 39))
        test("refresh", (268, 21, 291, 38), (267, 20, 271, 27), 3)
        test("CPU", (50, 66, 76, 82))
        test("GPU", (211, 66, 243, 82))
        test("large digits", (23, 91, 97, 126), (130, 92, 152, 113))
        test("CPU trace", (25, 140, 145, 181), (25, 133, 145, 139), 3)
        test("GPU trace", (188, 140, 308, 181), (188, 133, 308, 139), 3)
        test("capacity", (205, 207, 319, 228))
        test("meter", (27, 232, 52, 236), (27, 228, 52, 231), 3)
        load("hover-" + theme)
        test("hover readout", (28, 139, 90, 153), (93, 140, 103, 152))
        load("system-settings-" + theme)
        test("caption", (13, 56, 94, 70))
        test("selected segment", (48, 94, 101, 111), (35, 96, 45, 110))
        test("inactive choice", (243, 94, 292, 112))
        test("toggle track", (295, 133, 304, 141), (292, 125, 307, 128), 3)
        test("toggle thumb", (277, 133, 285, 140), (295, 133, 304, 141), 3)
        test("add action", (270, 185, 312, 199), (266, 184, 271, 191))
        test("secondary", (26, 213, 243, 230))
        load("form-" + theme)
        test("focus stroke", (53, 111, 118, 114), (53, 107, 118, 110), 3)
        test("input outline", (50, 170, 148, 174), (50, 176, 148, 178), 3)
        test("placeholder", (28, 120, 126, 136))
        test("provider", (23, 60, 76, 79), (17, 61, 21, 76))
        test("save", (292, 22, 322, 36), (286, 20, 291, 34))

        load("solid-" + theme)
        test("solid caption", (13, 56, 94, 70))
        load("alert-" + theme)
        test("balance warning", (155, 91, 318, 115))
        load("mini-" + theme)
        test("status text", (27, 0, 80, h / 2))
        test("mini graph", (81, 0, w / 2, h / 2), None, 3)
        load("tray-" + theme)
        test("diagnostic forced button", (29, 5, 99, 24))
    for host in ([] if len(sys.argv)>1 else ["dark", "light"]):
        for preference in ["system", "dark", "light"]:
            for suffix in ["", "-pressed"]:
                load(f"host-{host}-{preference}{suffix}")
                test("status label", (28, 0, 49, 30), (19, 0, 26, 5))
                test("status reading", (52, 0, 77, 30), (49, 0, 52, 30))
                test("graph", (80, 0, 104, 30), (77, 0, 80, 30), 3)
with open(out / "contrast.csv", "w") as f:
    writer = csv.writer(f)
    writer.writerow(
        [
            "file",
            "sample",
            "foreground_roi",
            "background_roi",
            "foreground",
            "background",
            "ratio",
            "threshold",
            "pass",
        ]
    )
    writer.writerows(rows)
print("Passed", sum(row[-1] for row in rows), "/", len(rows))

if len(sys.argv)>1 and not all(row[-1] for row in rows):
    raise SystemExit(1)
