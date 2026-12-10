#!/usr/bin/env python3
"""Render LinkedIn release banner from assets/banners/banner-fields-vX.Y.Z.txt."""
from __future__ import annotations

import re
import textwrap
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
BANNERS = ROOT / "assets" / "banners"
LOGO = ROOT / "assets" / "crisp-logo-square.jpg"

W, H = 1584, 792
BG = "#F4F4F4"
INK = "#111111"
MUTED = "#4A4A4A"
FOOT = "#6A6A6A"

FONT_CANDIDATES_BOLD = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf",
]
FONT_CANDIDATES_REG = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
]


def load_font(candidates: list[str], size: int) -> ImageFont.FreeTypeFont:
    for path in candidates:
        if Path(path).is_file():
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def parse_fields(path: Path) -> dict[str, str]:
    lines = [ln.rstrip() for ln in path.read_text(encoding="utf-8").splitlines()]
    out: dict[str, str] = {"headline": "", "benefit1": "", "benefit2": "", "benefit3": "", "tagline": ""}
    key = None
    buf: list[str] = []
    for ln in lines:
        if ln.startswith("headline:"):
            if key:
                out[key] = " ".join(buf).strip()
            key, buf = "headline", [ln.split(":", 1)[1].strip()]
        elif ln.startswith("benefit1:"):
            if key:
                out[key] = " ".join(buf).strip()
            key, buf = "benefit1", [ln.split(":", 1)[1].strip()]
        elif ln.startswith("benefit2:"):
            if key:
                out[key] = " ".join(buf).strip()
            key, buf = "benefit2", [ln.split(":", 1)[1].strip()]
        elif ln.startswith("benefit3:"):
            if key:
                out[key] = " ".join(buf).strip()
            key, buf = "benefit3", [ln.split(":", 1)[1].strip()]
        elif ln.startswith("tagline:"):
            if key:
                out[key] = " ".join(buf).strip()
            key, buf = "tagline", [ln.split(":", 1)[1].strip()]
        elif key and ln.strip():
            buf.append(ln.strip())
    if key:
        out[key] = " ".join(buf).strip()
    return out


def wrap(draw: ImageDraw.ImageDraw, text: str, font: ImageFont.FreeTypeFont, width: int) -> list[str]:
    words = text.split()
    if not words:
        return []
    lines: list[str] = []
    cur: list[str] = []
    for w in words:
        trial = (" ".join(cur + [w])).strip()
        if draw.textlength(trial, font=font) <= width:
            cur.append(w)
        else:
            if cur:
                lines.append(" ".join(cur))
            cur = [w]
    if cur:
        lines.append(" ".join(cur))
    return lines


def fit_font(
    draw: ImageDraw.ImageDraw,
    text: str,
    candidates: list[str],
    width: int,
    max_size: int,
    min_size: int,
    max_lines: int,
) -> tuple[ImageFont.FreeTypeFont, list[str]]:
    for size in range(max_size, min_size - 1, -2):
        font = load_font(candidates, size)
        lines = wrap(draw, text, font, width)
        if len(lines) <= max_lines:
            return font, lines
    font = load_font(candidates, min_size)
    return font, wrap(draw, text, font, width)[:max_lines]


def main() -> None:
    import sys

    ver = sys.argv[1] if len(sys.argv) > 1 else "v1.11.2"
    if not ver.startswith("v"):
        ver = f"v{ver}"
    fields_path = BANNERS / f"banner-fields-{ver}.txt"
    if not fields_path.is_file():
        raise SystemExit(f"missing {fields_path}")
    f = parse_fields(fields_path)
    img = Image.new("RGB", (W, H), BG)
    draw = ImageDraw.Draw(img)
    logo = Image.open(LOGO).convert("RGB")
    lh = int(H * 0.58)
    lw = int(logo.width * (lh / logo.height))
    logo = logo.resize((lw, lh), Image.Resampling.LANCZOS)
    img.paste(logo, (48, (H - lh) // 2))

    tx0, ty0 = 48 + lw + 56, 72
    tw = W - tx0 - 56

    wordmark = load_font(FONT_CANDIDATES_BOLD, 34)
    draw.text((tx0, ty0), "Crisp", fill=INK, font=wordmark)
    ver_font = load_font(FONT_CANDIDATES_BOLD, 52)
    draw.text((tx0, ty0 + 44), ver, fill=INK, font=ver_font)
    draw.line((tx0, ty0 + 112, tx0 + tw, ty0 + 112), fill=INK, width=2)

    head_font, head_lines = fit_font(draw, f["headline"], FONT_CANDIDATES_BOLD, tw, 40, 22, 2)
    y = ty0 + 130
    for ln in head_lines:
        draw.text((tx0, y), ln, fill=INK, font=head_font)
        y += head_font.size + 8

    ben_font = load_font(FONT_CANDIDATES_REG, 26)
    for key in ("benefit1", "benefit2", "benefit3"):
        txt = f["key"] if False else f[key]
        if not txt:
            continue
        for ln in wrap(draw, f"• {txt}", ben_font, tw):
            draw.text((tx0, y), ln, fill=MUTED, font=ben_font)
            y += ben_font.size + 6

    tag_font = load_font(FONT_CANDIDATES_REG, 22)
    draw.text((tx0, H - 72), f["tagline"], fill=FOOT, font=tag_font)
    draw.text((tx0, H - 42), "https://crisp-lang.org/", fill=FOOT, font=tag_font)

    out = BANNERS / f"linkedin-{ver}.png"
    img.save(out, format="PNG")
    print(out)


if __name__ == "__main__":
    main()