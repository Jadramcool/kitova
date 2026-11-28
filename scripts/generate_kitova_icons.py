#!/usr/bin/env python3
"""Generate Kitova's forged-steel app and tool icon family.

The assets are original SVG geometry and are rendered locally through
Chrome/Edge, so regeneration does not depend on a remote icon package.
"""

from __future__ import annotations

import struct
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
BRAND_DIR = ROOT / "src" / "assets" / "brand"
TOOL_DIR = ROOT / "src" / "assets" / "tool-icons"
APP_ICON_DIR = ROOT / "src-tauri" / "icons"

BRAND_MARK = """
  <g fill="none" stroke="#F4F8FA" stroke-width="15" stroke-linecap="round">
    <path d="M28 18v26"/>
    <path d="M28 56v26"/>
    <path d="M43 49 67 25"/>
    <path d="M43 51 68 75"/>
  </g>
  <circle cx="43" cy="50" r="6" fill="#65D2E4"/>
"""

TOOL_ACCENTS = {
    "activity": "#69CDEA",
    "clipboard": "#67D6B8",
    "hello": "#F0C66A",
    "hide": "#ADA6EE",
    "json": "#72B6EC",
    "note": "#E5B658",
    "password": "#66D4C7",
    "pin": "#77C9E8",
    "qr": "#5CD4D1",
    "restore": "#77BDE9",
    "system": "#A2ABEA",
    "terminal": "#A2B4C1",
    "text-kit": "#A4ACEA",
    "timer": "#EC897E",
}

TOOL_GLYPHS = {
    "activity": """
      <path d="M12 53h15l8-22 13 42 9-28 7 8h24"/>
      <circle cx="50" cy="51" r="3.5" fill="#65D2E4" stroke="none"/>
    """,
    "clipboard": """
      <rect x="24" y="18" width="52" height="68" rx="8"/>
      <path d="M39 18v-6h22v6M36 37h28M36 50h28M36 63h18"/>
    """,
    "hello": """
      <path d="M50 13v20M50 67v20M13 50h20M67 50h20M24 24l14 14M62 62l14 14M76 24 62 38M38 62 24 76"/>
      <circle cx="50" cy="50" r="8" fill="#F0C66A" stroke="none"/>
    """,
    "hide": """
      <path d="M14 50s13-22 36-22 36 22 36 22-13 22-36 22S14 50 14 50Z"/>
      <circle cx="50" cy="50" r="10"/>
      <path d="M22 78 78 22"/>
    """,
    "json": """
      <path d="M38 16H25v68h13M62 16h13v68H62"/>
      <circle cx="44" cy="38" r="3.5" fill="#72B6EC" stroke="none"/>
      <circle cx="56" cy="50" r="3.5" fill="#72B6EC" stroke="none"/>
      <circle cx="44" cy="62" r="3.5" fill="#72B6EC" stroke="none"/>
    """,
    "note": """
      <path d="M27 14h34l14 14v58H27Z"/>
      <path d="M61 14v15h14M38 44h25M38 56h25M38 68h16"/>
    """,
    "password": """
      <circle cx="35" cy="35" r="12"/>
      <path d="m44 44 32 32M59 59l8-8M69 69l8-8"/>
      <circle cx="35" cy="35" r="3.5" fill="#66D4C7" stroke="none"/>
    """,
    "pin": """
      <path d="M33 15h34M38 22h24l-4 27 10 11H32l10-11-4-27ZM50 60v26"/>
      <circle cx="50" cy="33" r="3.5" fill="#77C9E8" stroke="none"/>
    """,
    "qr": """
      <rect x="14" y="14" width="24" height="24" rx="3"/>
      <rect x="62" y="14" width="24" height="24" rx="3"/>
      <rect x="14" y="62" width="24" height="24" rx="3"/>
      <path d="M22 22h8v8h-8zM70 22h8v8h-8zM22 70h8v8h-8zM50 14v12M50 34v14M62 50h24M46 50h8v36M62 62h10v10H62z"/>
    """,
    "restore": """
      <path d="M20 35h48L58 25M80 65H32l10 10"/>
      <circle cx="20" cy="35" r="3.5" fill="#77BDE9" stroke="none"/>
      <circle cx="80" cy="65" r="3.5" fill="#77BDE9" stroke="none"/>
    """,
    "system": """
      <rect x="14" y="14" width="29" height="29" rx="7"/>
      <rect x="57" y="14" width="29" height="29" rx="7"/>
      <rect x="14" y="57" width="29" height="29" rx="7"/>
      <rect x="57" y="57" width="29" height="29" rx="7" fill="#A2ABEA" stroke="none"/>
    """,
    "terminal": """
      <rect x="12" y="18" width="76" height="64" rx="10"/>
      <path d="m29 39 12 11-12 11M50 61h20"/>
      <circle cx="22" cy="28" r="2" fill="#A2B4C1" stroke="none"/>
      <circle cx="30" cy="28" r="2" fill="#A2B4C1" stroke="none"/>
    """,
    "text-kit": """
      <path d="M18 24h32M34 24v53M25 77h18M60 39h24M72 39v39M64 78h16"/>
      <path d="m55 20 8 8" stroke="#A4ACEA"/>
    """,
    "timer": """
      <circle cx="50" cy="56" r="29"/>
      <path d="M50 27v-8M42 16h16M50 56l15-12M76 35l5-5"/>
      <circle cx="50" cy="56" r="3" fill="#EC897E" stroke="none"/>
    """,
}


def mark_svg() -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%" viewBox="0 0 100 100">
{BRAND_MARK}
</svg>
"""


def app_icon_svg() -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%" viewBox="0 0 256 256">
  <defs>
    <linearGradient id="plate" x1="30" y1="18" x2="210" y2="242" gradientUnits="userSpaceOnUse">
      <stop stop-color="#2B3B44"/>
      <stop offset="0.48" stop-color="#172229"/>
      <stop offset="1" stop-color="#0B1115"/>
    </linearGradient>
    <radialGradient id="halo" cx="0" cy="0" r="1" gradientTransform="translate(194 48) rotate(132) scale(154)" gradientUnits="userSpaceOnUse">
      <stop stop-color="#65D2E4" stop-opacity=".24"/>
      <stop offset="1" stop-color="#65D2E4" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="bevel" x1="32" y1="20" x2="220" y2="240" gradientUnits="userSpaceOnUse">
      <stop stop-color="#FFFFFF" stop-opacity=".22"/>
      <stop offset=".42" stop-color="#FFFFFF" stop-opacity="0"/>
      <stop offset="1" stop-color="#000000" stop-opacity=".32"/>
    </linearGradient>
  </defs>
  <rect x="8" y="8" width="240" height="240" rx="58" fill="url(#plate)"/>
  <rect x="8" y="8" width="240" height="240" rx="58" fill="url(#halo)"/>
  <rect x="9" y="9" width="238" height="238" rx="57" fill="none" stroke="url(#bevel)" stroke-width="2"/>
  <g transform="translate(38 38) scale(1.8)">
{BRAND_MARK}
  </g>
</svg>
"""


def tool_icon_svg(key: str) -> str:
    accent = TOOL_ACCENTS[key]
    glyph = TOOL_GLYPHS[key]
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%" viewBox="0 0 256 256">
  <defs>
    <linearGradient id="plate" x1="24" y1="16" x2="224" y2="242" gradientUnits="userSpaceOnUse">
      <stop stop-color="#293942"/>
      <stop offset=".52" stop-color="#172229"/>
      <stop offset="1" stop-color="#0C1216"/>
    </linearGradient>
    <radialGradient id="halo" cx="0" cy="0" r="1" gradientTransform="translate(198 46) rotate(135) scale(150)" gradientUnits="userSpaceOnUse">
      <stop stop-color="{accent}" stop-opacity=".2"/>
      <stop offset="1" stop-color="{accent}" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect x="8" y="8" width="240" height="240" rx="56" fill="url(#plate)"/>
  <rect x="8" y="8" width="240" height="240" rx="56" fill="url(#halo)"/>
  <rect x="9" y="9" width="238" height="238" rx="55" fill="none" stroke="#FFFFFF" stroke-opacity=".13" stroke-width="2"/>
  <rect x="8" y="8" width="240" height="240" rx="56" fill="none" stroke="{accent}" stroke-opacity=".34" stroke-width="2"/>
  <path d="M32 224h30" stroke="{accent}" stroke-width="6" stroke-linecap="round"/>
  <g transform="translate(42 42) scale(1.72)" fill="none" stroke="#F4F8FA" stroke-width="6" stroke-linecap="round" stroke-linejoin="round">
{glyph}
  </g>
</svg>
"""


def chrome_executable() -> Path:
    candidates = [
        Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    ]
    for path in candidates:
        if path.exists():
            return path
    raise RuntimeError("Chrome or Edge is required to rasterize icons")


def render_png(chrome: Path, svg_path: Path, png_path: Path, size: int) -> None:
    high_resolution = max(size, 512)
    with tempfile.TemporaryDirectory(prefix="kitova-icon-") as profile:
        raw_path = png_path.with_name(f".{png_path.stem}-{high_resolution}.png")
        subprocess.run(
            [
                str(chrome),
                "--headless=new",
                "--disable-gpu",
                "--hide-scrollbars",
                "--force-device-scale-factor=1",
                f"--window-size={high_resolution},{high_resolution}",
                "--default-background-color=00000000",
                f"--user-data-dir={profile}",
                f"--screenshot={raw_path}",
                svg_path.as_uri(),
            ],
            check=True,
            capture_output=True,
        )
        with Image.open(raw_path) as image:
            rendered = image.convert("RGBA")
            if rendered.size != (size, size):
                rendered = rendered.resize((size, size), Image.Resampling.LANCZOS)
            rendered.save(png_path)
        raw_path.unlink(missing_ok=True)


def write_ico(path: Path, images: list[tuple[int, bytes]]) -> None:
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = b""
    body = b""
    for size, data in images:
        dimension = size if size < 256 else 0
        entries += struct.pack(
            "<BBBBHHII",
            dimension,
            dimension,
            0,
            0,
            1,
            32,
            len(data),
            offset,
        )
        body += data
        offset += len(data)
    path.write_bytes(header + entries + body)


def main() -> None:
    for directory in (BRAND_DIR, TOOL_DIR, APP_ICON_DIR):
        directory.mkdir(parents=True, exist_ok=True)

    brand_path = BRAND_DIR / "kitova-mark.svg"
    brand_app_path = BRAND_DIR / "kitova-app.svg"
    app_svg_path = APP_ICON_DIR / "app-icon.svg"
    brand_path.write_text(mark_svg(), encoding="utf-8")
    brand_app_path.write_text(app_icon_svg(), encoding="utf-8")
    app_svg_path.write_text(app_icon_svg(), encoding="utf-8")

    for key in TOOL_ACCENTS:
        (TOOL_DIR / f"{key}.svg").write_text(tool_icon_svg(key), encoding="utf-8")

    (TOOL_DIR / "THIRD_PARTY_NOTICES.md").write_text(
        "# Kitova Tool Icons\n\n"
        "The icon geometry and forged-plate treatment are original Kitova assets.\n"
        "They are generated by `scripts/generate_kitova_icons.py` and do not require\n"
        "an external icon package at build time.\n",
        encoding="utf-8",
    )

    chrome = chrome_executable()
    for key in TOOL_ACCENTS:
        render_png(chrome, TOOL_DIR / f"{key}.svg", TOOL_DIR / f"{key}.png", 256)

    app_images: list[tuple[int, bytes]] = []
    for name, size in (("32x32.png", 32), ("128x128.png", 128), ("icon.png", 512)):
        target = APP_ICON_DIR / name
        render_png(chrome, app_svg_path, target, size)
    for size in (16, 24, 32, 48, 64, 128, 256):
        with tempfile.TemporaryDirectory(prefix="kitova-app-icon-") as temp_dir:
            png_path = Path(temp_dir) / f"{size}.png"
            render_png(chrome, app_svg_path, png_path, size)
            app_images.append((size, png_path.read_bytes()))
    write_ico(APP_ICON_DIR / "icon.ico", app_images)

    icns_images: list[Image.Image] = []
    for size in (16, 32, 64, 128, 256, 512, 1024):
        with tempfile.TemporaryDirectory(prefix="kitova-icns-") as temp_dir:
            png_path = Path(temp_dir) / f"{size}.png"
            render_png(chrome, app_svg_path, png_path, size)
            with Image.open(png_path) as image:
                icns_images.append(image.convert("RGBA").copy())
    icns_images[0].save(
        APP_ICON_DIR / "icon.icns",
        format="ICNS",
        append_images=icns_images[1:],
    )

    print(f"generated brand mark: {brand_path}")
    print(f"generated {len(TOOL_ACCENTS)} tool icons in {TOOL_DIR}")
    print(f"generated Windows and macOS app icons in {APP_ICON_DIR}")


if __name__ == "__main__":
    main()
