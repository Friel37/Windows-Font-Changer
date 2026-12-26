"""Build the website's image assets from files already in the repository.

Usage (from the repository root):
    python site/tools/build_assets.py [--font path/to/PlusJakartaSans[wght].ttf]

Requires Pillow with AVIF and WebP support (pip install pillow).
Every input comes from this repository:
  - docs/screenshots/*.png     -> site/assets/screenshots/*.{avif,webp,png}
  - windows-font-changer.ico   -> site/assets/icon*.png, apple-touch-icon.png, site/favicon.ico
  - the app icon + a screenshot -> site/assets/og-image.png (1200x630 social card)

--font is only used to draw text on the social card. Download it from
https://github.com/google/fonts/tree/main/ofl/plusjakartasans and pass the
variable TTFs (PlusJakartaSans[wght].ttf and PlusJakartaSans-Italic[wght].ttf).
Without --font the script falls back to Segoe UI Bold from C:/Windows/Fonts.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "site" / "assets"
SHOTS = OUT / "screenshots"
SCREENSHOTS = ["elements-preview", "system-ui-dark"]


def load_icon() -> Image.Image:
    ico = Image.open(ROOT / "windows-font-changer.ico")
    sizes = sorted(ico.info.get("sizes", {(256, 256)}), reverse=True)
    ico.size = sizes[0]
    return ico.convert("RGBA")


def round_corners(image: Image.Image, radius: int) -> Image.Image:
    mask = Image.new("L", image.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, *image.size), radius=radius, fill=255)
    out = image.convert("RGBA")
    out.putalpha(mask)
    return out


def build_screenshots() -> None:
    SHOTS.mkdir(parents=True, exist_ok=True)
    for name in SCREENSHOTS:
        src = Image.open(ROOT / "docs" / "screenshots" / f"{name}.png").convert("RGB")
        for width in (1440, 720):
            height = round(src.height * width / src.width)
            frame = src if width == src.width else src.resize((width, height), Image.LANCZOS)
            frame.save(SHOTS / f"{name}-{width}.avif", quality=58, speed=4)
            frame.save(SHOTS / f"{name}-{width}.webp", quality=84, method=6)
            if width == 1440:
                frame.save(SHOTS / f"{name}-{width}.png", optimize=True)
        print(f"screenshots: {name}")


def build_icons() -> None:
    icon = load_icon()
    icon.resize((96, 96), Image.LANCZOS).save(OUT / "icon-96.png", optimize=True)
    icon.resize((192, 192), Image.LANCZOS).save(OUT / "icon-192.png", optimize=True)

    # iOS fills transparent corners with black, so flatten the touch icon on white.
    touch = Image.new("RGBA", (180, 180), (255, 255, 255, 255))
    touch.alpha_composite(icon.resize((180, 180), Image.LANCZOS))
    touch.convert("RGB").save(OUT / "apple-touch-icon.png", optimize=True)

    # Browsers and crawlers probe /favicon.ico at the site root.
    icon.save(ROOT / "site" / "favicon.ico", sizes=[(16, 16), (32, 32), (48, 48)])
    print("icons done")


def font(size: int, weight: int, path: Path | None) -> ImageFont.FreeTypeFont:
    if path is not None:
        f = ImageFont.truetype(str(path), size)
        try:
            f.set_variation_by_axes([weight])
        except OSError:
            pass
        return f
    fallback = Path(r"C:\Windows\Fonts\seguisb.ttf")
    return ImageFont.truetype(str(fallback), size)


def build_og_image(font_path: Path | None) -> None:
    W, H = 1200, 630
    bg = (247, 249, 252)
    ink = (27, 35, 49)
    muted = (84, 96, 115)
    accent = (35, 79, 170)
    tint = (222, 233, 254)

    card = Image.new("RGBA", (W, H), (*bg, 255))
    draw = ImageDraw.Draw(card)

    # Back tile motif, echoing the app icon.
    draw.rounded_rectangle((706, 58, 1160, 512), radius=44, fill=(*tint, 255))

    # App screenshot bleeding off the right edge.
    shot = Image.open(SHOTS / "elements-preview-1440.webp").convert("RGB")
    shot_w = 620
    shot_h = round(shot.height * shot_w / shot.width)
    shot = round_corners(shot.resize((shot_w, shot_h), Image.LANCZOS), 20)
    sx, sy = 636, 140

    shadow_mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(shadow_mask).rounded_rectangle(
        (sx, sy + 18, sx + shot_w, sy + shot_h + 18), radius=20, fill=95
    )
    shadow_mask = shadow_mask.filter(ImageFilter.GaussianBlur(24))
    shadow = Image.new("RGBA", (W, H), (20, 30, 50, 0))
    shadow.putalpha(shadow_mask)
    card = Image.alpha_composite(card, shadow)

    border = round_corners(
        Image.new("RGB", (shot_w + 8, shot_h + 8), (255, 255, 255)), 24
    )
    card.alpha_composite(border, (sx - 4, sy - 4))
    card.alpha_composite(shot, (sx, sy))

    # Brand row.
    icon = load_icon().resize((72, 72), Image.LANCZOS)
    card.alpha_composite(icon, (72, 60))
    draw = ImageDraw.Draw(card)
    brand_font = font(28, 700, font_path)
    draw.text((160, 84), "Windows Font Changer", font=brand_font, fill=ink, anchor="lm")

    # Headline.
    headline_font = font(60, 800, font_path)
    lines = ["Change the font", "in Windows 11", "& Windows 10"]
    y = 176
    for line in lines:
        draw.text((72, y), line, font=headline_font, fill=ink)
        y += 68

    # Sub copy.
    sub_font = font(24, 500, font_path)
    draw.text((72, 404), "Free and open source. Preview every change,", font=sub_font, fill=muted)
    draw.text((72, 438), "then restore your original fonts in a click.", font=sub_font, fill=muted)

    # Pill.
    pill_font = font(21, 700, font_path)
    pill_text = "Windows 10 & 11  ·  Single .exe  ·  MIT license"
    tb = draw.textbbox((0, 0), pill_text, font=pill_font)
    tw, th = tb[2] - tb[0], tb[3] - tb[1]
    px, py = 72, 512
    draw.rounded_rectangle(
        (px, py, px + tw + 44, py + th + 28), radius=(th + 28) // 2, fill=(232, 239, 255)
    )
    draw.text((px + 22, py + 14 - tb[1]), pill_text, font=pill_font, fill=accent)

    card.convert("RGB").save(OUT / "og-image.png", optimize=True)
    print("og-image done")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--font", type=Path, default=None, help="Plus Jakarta Sans variable TTF")
    args = parser.parse_args()
    if args.font is not None and not args.font.exists():
        print(f"font not found: {args.font}", file=sys.stderr)
        return 1
    build_screenshots()
    build_icons()
    build_og_image(args.font)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
