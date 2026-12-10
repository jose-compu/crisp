#!/usr/bin/env python3
"""Render LinkedIn release banner from assets/banners/banner-fields-vX.Y.Z.txt."""
from __future__ import annotations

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

WORDMARK = "Crisp Programming Language"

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


def benefit_blocks(
    draw: ImageDraw.ImageDraw,
    benefits: list[str],
    font: ImageFont.FreeTypeFont,
    tw: int,
) -> list[list[str]]:
    hang = draw.textlength("• ", font=font)
    body_w = max(1, int(tw - hang))
    blocks: list[list[str]] = []
    for b in benefits:
        if not b:
            continue
        blocks.append(wrap(draw, b, font, body_w))
    return blocks


def blocks_line_count(blocks: list[list[str]]) -> int:
    return sum(len(b) for b in blocks)


def body_height(
    headline_lines: list[str],
    head_font: ImageFont.FreeTypeFont,
    ben_blocks: list[list[str]],
    ben_font: ImageFont.FreeTypeFont,
) -> int:
    h = len(headline_lines) * (head_font.size + 10)
    h += blocks_line_count(ben_blocks) * (ben_font.size + 10)
    return h


def draw_benefit_blocks(
    draw: ImageDraw.ImageDraw,
    tx0: int,
    y: int,
    blocks: list[list[str]],
    font: ImageFont.FreeTypeFont,
) -> int:
    hang = draw.textlength("• ", font=font)
    for block in blocks:
        for i, ln in enumerate(block):
            if i == 0:
                draw.text((tx0, y), f"• {ln}", fill=MUTED, font=font)
            else:
                draw.text((tx0 + hang, y), ln, fill=MUTED, font=font)
            y += font.size + 10
    return y


def main() -> None:
    import sys

    ver = sys.argv[1] if len(sys.argv) > 1 else "v1.11.2"
    if not ver.startswith("v"):
        ver = f"v{ver}"
    fields_path = BANNERS / f"banner-fields-{ver}.txt"
    if not fields_path.is_file():
        raise SystemExit(f"missing {fields_path}")
    f = parse_fields(fields_path)
    tagline = f["tagline"].strip() or f"{WORDMARK} · {ver}"

    img = Image.new("RGB", (W, H), BG)
    draw = ImageDraw.Draw(img)
    logo = Image.open(LOGO).convert("RGB")
    lh = int(H * 0.58)
    lw = int(logo.width * (lh / logo.height))
    logo = logo.resize((lw, lh), Image.Resampling.LANCZOS)
    img.paste(logo, (48, (H - lh) // 2))

    tx0, ty0 = 48 + lw + 56, 52
    tw = W - tx0 - 56
    footer_top = H - 78

    ver_font = load_font(FONT_CANDIDATES_BOLD, 50)
    wm_font, wm_lines = fit_font(draw, WORDMARK, FONT_CANDIDATES_BOLD, tw, 56, 44, 2)
    if wm_font.size < ver_font.size:
        wm_font, wm_lines = fit_font(draw, WORDMARK, FONT_CANDIDATES_BOLD, tw, 56, ver_font.size, 2)
    y = ty0
    for ln in wm_lines:
        draw.text((tx0, y), ln, fill=INK, font=wm_font)
        y += wm_font.size + 4
    y += 4
    draw.text((tx0, y), ver, fill=INK, font=ver_font)
    y += ver_font.size + 12
    draw.line((tx0, y, tx0 + tw, y), fill=INK, width=2)
    y += 18
    body_top = y

    benefits = [f["benefit1"], f["benefit2"], f["benefit3"]]
    head_max, head_min = 52, 26
    ben_max, ben_min = 36, 22

    head_font = load_font(FONT_CANDIDATES_BOLD, head_min)
    head_lines: list[str] = []
    ben_font = load_font(FONT_CANDIDATES_REG, ben_min)
    ben_blocks: list[list[str]] = []

    for ben_size in range(ben_max, ben_min - 1, -2):
        for head_size in range(head_max, head_min - 1, -2):
            hf = load_font(FONT_CANDIDATES_BOLD, head_size)
            hl = wrap(draw, f["headline"], hf, tw)
            if len(hl) > 2:
                continue
            bf = load_font(FONT_CANDIDATES_REG, ben_size)
            bl = benefit_blocks(draw, benefits, bf, tw)
            if body_height(hl, hf, bl, bf) <= footer_top - body_top:
                head_font, head_lines = hf, hl
                ben_font, ben_blocks = bf, bl
                break
        if head_lines:
            break

    if not head_lines:
        head_font, head_lines = fit_font(draw, f["headline"], FONT_CANDIDATES_BOLD, tw, head_max, head_min, 2)
        ben_font = load_font(FONT_CANDIDATES_REG, ben_min)
        ben_blocks = benefit_blocks(draw, benefits, ben_font, tw)

    for ln in head_lines:
        draw.text((tx0, y), ln, fill=INK, font=head_font)
        y += head_font.size + 10
    y += 4
    y = draw_benefit_blocks(draw, tx0, y, ben_blocks, ben_font)

    tag_font, tag_lines = fit_font(draw, tagline, FONT_CANDIDATES_REG, tw, 22, 16, 2)
    url_font = load_font(FONT_CANDIDATES_REG, 20)
    ty = footer_top
    for ln in tag_lines:
        draw.text((tx0, ty), ln, fill=FOOT, font=tag_font)
        ty += tag_font.size + 4
    draw.text((tx0, ty + 2), "https://crisp-lang.org/", fill=FOOT, font=url_font)

    out = BANNERS / f"linkedin-{ver}.png"
    img.save(out, format="PNG")
    print(out)


if __name__ == "__main__":
    main()