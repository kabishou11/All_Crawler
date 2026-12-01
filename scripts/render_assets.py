#!/usr/bin/env python3
"""Rasterize committed SVG marks to PNG (logo 512, social preview 1280x640)."""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
INK = (11, 18, 32, 255)
PANEL = (30, 41, 59, 255)
ORANGE = (249, 115, 22, 255)
ORANGE_SOFT = (251, 146, 60, 255)
CREAM = (255, 247, 237, 255)
SLATE = (203, 213, 225, 255)
MUTED = (148, 163, 184, 255)


def _font(size: int, weight: str = "Bold") -> ImageFont.FreeTypeFont:
    candidates = [
        f"/usr/share/fonts/truetype/macos/Inter-{weight}.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]
    for path in candidates:
        if Path(path).is_file():
            return ImageFont.truetype(path, size=size)
    return ImageFont.load_default()


def draw_mark(draw: ImageDraw.ImageDraw, origin: tuple[int, int], size: int) -> None:
    x, y = origin
    radius = int(size * 0.21)
    box = [x, y, x + size, y + size]
    draw.rounded_rectangle(box, radius=radius, fill=PANEL)
    cx = x + size // 2
    cy = y + int(size * 0.62)
    for r, width, fill in (
        (int(size * 0.33), max(3, size // 36), (*ORANGE[:3], 55)),
        (int(size * 0.23), max(3, size // 36), (*ORANGE[:3], 110)),
        (int(size * 0.13), max(4, size // 32), ORANGE),
    ):
        bbox = [cx - r, cy - r, cx + r, cy + r]
        draw.ellipse(bbox, outline=fill if isinstance(fill, tuple) and len(fill) == 4 else ORANGE, width=width)
    core = max(6, size // 22)
    draw.ellipse([cx - core, cy - core, cx + core, cy + core], fill=ORANGE)
    draw.ellipse([cx - core // 2, cy - core // 2, cx + core // 2, cy + core // 2], fill=CREAM)
    sun_r = int(size * 0.09)
    sx, sy = x + int(size * 0.73), y + int(size * 0.29)
    draw.ellipse([sx - sun_r, sy - sun_r, sx + sun_r, sy + sun_r], fill=ORANGE)
    inner = max(4, sun_r // 3)
    draw.ellipse([sx - inner, sy - inner, sx + inner, sy + inner], fill=CREAM)
    n1 = (x + int(size * 0.26), y + int(size * 0.33))
    n2 = (x + int(size * 0.36), y + int(size * 0.23))
    n3 = (x + int(size * 0.45), y + int(size * 0.30))
    draw.line([n1, n2, n3, (sx - sun_r // 2, sy)], fill=ORANGE_SOFT, width=max(3, size // 90))
    draw.ellipse([n1[0] - 6, n1[1] - 6, n1[0] + 6, n1[1] + 6], fill=CREAM)
    draw.ellipse([n2[0] - 4, n2[1] - 4, n2[0] + 4, n2[1] + 4], fill=ORANGE_SOFT)


def render_logo(path: Path, size: int = 512) -> None:
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image, "RGBA")
    draw_mark(draw, (0, 0), size)
    image.save(path, "PNG")


def render_social(path: Path) -> None:
    width, height = 1280, 640
    image = Image.new("RGBA", (width, height), INK)
    overlay = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    blob = ImageDraw.Draw(overlay, "RGBA")
    blob.ellipse([860, -220, 1400, 320], fill=(249, 115, 22, 40))
    blob.ellipse([980, -40, 1380, 360], fill=(251, 146, 60, 28))
    image = Image.alpha_composite(image, overlay)
    draw_mark(ImageDraw.Draw(image, "RGBA"), (88, 168), 268)
    draw = ImageDraw.Draw(image, "RGBA")
    draw.rectangle([0, 612, 1280, 640], fill=ORANGE)
    draw.text((400, 188), "All_Crawler", font=_font(72, "Bold"), fill=CREAM)
    draw.text((400, 278), "Bing  ·  Yahoo  ·  X", font=_font(30, "SemiBold"), fill=ORANGE)
    draw.text(
        (400, 338),
        "Modular search toolkit with a documented CLI and MCP interface",
        font=_font(24, "Regular"),
        fill=SLATE,
    )
    draw.text(
        (400, 430),
        "Apache-2.0   ·   user-supplied credentials   ·   no bundled anti-bot bypass",
        font=_font(18, "Regular"),
        fill=MUTED,
    )
    image.convert("RGB").save(path, "PNG")


def main() -> None:
    ASSETS.mkdir(exist_ok=True)
    render_logo(ASSETS / "logo.png", 512)
    render_logo(ASSETS / "logo-128.png", 128)
    render_social(ASSETS / "social-preview.png")
    print("wrote", ASSETS / "logo.png")
    print("wrote", ASSETS / "logo-128.png")
    print("wrote", ASSETS / "social-preview.png")


if __name__ == "__main__":
    main()
