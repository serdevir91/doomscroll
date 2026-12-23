"""Draws every launcher icon and the README banner (macOS font). Needs Pillow."""

import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
RES = ROOT / "android/app/src/main/res"
IOS = ROOT / "ios/Runner/Assets.xcassets/AppIcon.appiconset"
COLORS = ["#25F4EE", "#FFFFFF", "#FF3B5C"]


def mark(size, scale):
    """Three stacked video cards with a play sign on the front one."""
    s = size * 4
    im = Image.new("RGBA", (s, s))
    d = ImageDraw.Draw(im)
    w, h = s * 0.40 * scale, s * 0.56 * scale
    step = s * 0.105 * scale
    for i, color in enumerate(COLORS):
        k = 0.80 + 0.10 * i
        cx, cy = s / 2, s / 2 + (i - 1) * step
        box = [cx - w * k / 2, cy - h * k / 2, cx + w * k / 2, cy + h * k / 2]
        gap = s * 0.018 * scale
        d.rounded_rectangle(
            [box[0] - gap, box[1] - gap, box[2] + gap, box[3] + gap],
            radius=s * 0.075 * scale, fill="#0B0B0F",
        )
        d.rounded_rectangle(box, radius=s * 0.06 * scale, fill=color)
    cy, t = s / 2 + step, s * 0.085 * scale
    d.polygon([(s / 2 - t * 0.8, cy - t), (s / 2 - t * 0.8, cy + t), (s / 2 + t, cy)], fill="#0B0B0F")
    return im.resize((size, size), Image.LANCZOS)


def on_black(im):
    out = Image.new("RGB", im.size, "#0B0B0F")
    out.paste(im, (0, 0), im)
    return out


icon = on_black(mark(1024, 1.15))
icon.save(ROOT / "assets/icon/icon.png")

DENSITY = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
for name, k in DENSITY.items():
    folder = RES / f"mipmap-{name}"
    folder.mkdir(exist_ok=True)
    icon.resize((int(48 * k),) * 2, Image.LANCZOS).save(folder / "ic_launcher.png")
    mark(int(108 * k), 0.80).save(folder / "ic_launcher_foreground.png")
adaptive = RES / "mipmap-anydpi-v26"
adaptive.mkdir(exist_ok=True)
(adaptive / "ic_launcher.xml").write_text("""<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background"/>
    <foreground android:drawable="@mipmap/ic_launcher_foreground"/>
</adaptive-icon>
""")
(RES / "values/colors.xml").write_text("""<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="ic_launcher_background">#0B0B0F</color>
</resources>
""")

for entry in json.loads((IOS / "Contents.json").read_text())["images"]:
    side = round(float(entry["size"].split("x")[0]) * int(entry.get("scale", "1x")[0]))
    icon.resize((side, side), Image.LANCZOS).save(IOS / entry["filename"])

banner = Image.new("RGB", (1280, 400), "#0B0B0F")
logo = mark(360, 1.15)
banner.paste(logo, (70, 20), logo)
d = ImageDraw.Draw(banner)
font = "/System/Library/Fonts/HelveticaNeue.ttc"
d.text((450, 105), "Doomscroll", font=ImageFont.truetype(font, 110, index=1), fill="#FFFFFF")
d.text((456, 245), "TikTok, Reels and Shorts in one feed", font=ImageFont.truetype(font, 38), fill="#A8A8B3")
banner.save(ROOT / "docs/images/banner.png")
