#!/usr/bin/env python3
"""Generate light/dark SVG icon sets for Kitova plugins and features.

Each icon is a 64×64 rounded tile with an emblem drawn in SVG. Styles mix flat,
skeuomorphic, and liquid-glass treatments; light and dark variants change the
tile palette and highlight intensity.
"""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "src" / "assets" / "plugin-icons"

# key -> (light c1, light c2, dark c1, dark c2, style)
PALETTES = {
    "json": ("#34c98a", "#15956f", "#1f7a5c", "#0d4d3c", "flat"),
    "image": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "skeuo"),
    "image-convert": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "glass"),
    "image-resize": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "flat"),
    "image-crop": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "flat"),
    "image-watermark": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "glass"),
    "file": ("#ffb454", "#ea7f25", "#9c5b1c", "#5e3510", "skeuo"),
    "file-rename": ("#ffb454", "#ea7f25", "#9c5b1c", "#5e3510", "flat"),
    "file-hash": ("#ffb454", "#ea7f25", "#9c5b1c", "#5e3510", "flat"),
    "file-duplicate": ("#ffb454", "#ea7f25", "#9c5b1c", "#5e3510", "glass"),
    "network": ("#33d1d6", "#1285b8", "#146d80", "#0a3f55", "skeuo"),
    "network-block": ("#ff7b7b", "#d14343", "#8b3030", "#4d1a1a", "flat"),
    "network-throttle": ("#33d1d6", "#1285b8", "#146d80", "#0a3f55", "flat"),
    "network-diagnostics": ("#33d1d6", "#1285b8", "#146d80", "#0a3f55", "glass"),
    "network-speed": ("#33d1d6", "#1285b8", "#146d80", "#0a3f55", "glass"),
    "api": ("#7c83ff", "#4a4fd6", "#3d429e", "#22265e", "skeuo"),
    "api-new": ("#7c83ff", "#4a4fd6", "#3d429e", "#22265e", "flat"),
    "api-curl": ("#7c83ff", "#4a4fd6", "#3d429e", "#22265e", "flat"),
    "search": ("#a17bff", "#6b46e5", "#4f369c", "#2c1e5e", "skeuo"),
    "flutter": ("#4fc3f7", "#1976d2", "#195a9c", "#0c3157", "glass"),
    "monitor": ("#3dd6b5", "#1b8f9e", "#165d6b", "#0b333d", "glass"),
    "scene": ("#ff9a62", "#e05a5a", "#8b3d3a", "#4d2022", "skeuo"),
    "scene-run": ("#ffb15a", "#e0663c", "#8f3f2a", "#4d2117", "glass"),
    "system": ("#8b98a8", "#4b5868", "#3b4655", "#1f2733", "skeuo"),
    "pin": ("#ff8b8b", "#d14b4b", "#8a3333", "#4a1b1b", "flat"),
    "hide": ("#8b98a8", "#4b5868", "#3b4655", "#1f2733", "flat"),
    "restore": ("#5aa9ff", "#3575e8", "#2a5fb8", "#173a78", "flat"),
    "clipboard": ("#7fb2ff", "#4a78d6", "#2f4f96", "#172b57", "skeuo"),
    "terminal": ("#4f5d75", "#28303f", "#222937", "#10141d", "flat"),
    "note": ("#ffd166", "#f0a93a", "#8f6320", "#523711", "skeuo"),
    "timer": ("#ff9f7a", "#e2574c", "#8c3530", "#4b1b19", "glass"),
    "activity": ("#3dd6b5", "#1b8f9e", "#165d6b", "#0b333d", "flat"),
    "hello": ("#ff8fb1", "#e0527f", "#8a3350", "#4a1b2b", "glass"),
    "hello-quick": ("#ff8fb1", "#e0527f", "#8a3350", "#4a1b2b", "flat"),
    "hello-headless": ("#ff8fb1", "#e0527f", "#8a3350", "#4a1b2b", "glass"),
    "textkit": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "skeuo"),
    "text-base64": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "flat"),
    "text-url": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "flat"),
    "text-jwt": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "glass"),
    "text-date": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "flat"),
    "text-uuid": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "flat"),
    "text-sha": ("#8f7bff", "#5a4bd6", "#3e338f", "#201a4d", "glass"),
    "qr": ("#566273", "#232a36", "#2f3846", "#141922", "flat"),
    "password": ("#ff9f5a", "#e0623c", "#8c3c26", "#4a1f13", "glass"),
}

EMBLEMS = {
    "json": '''
      <path d="M25 17c-4 0-6 2-6 6v4c0 2-1 3-3 4 2 1 3 2 3 4v4c0 4 2 6 6 6"/>
      <path d="M39 17c4 0 6 2 6 6v4c0 2 1 3 3 4-2 1-3 2-3 4v4c0 4-2 6-6 6"/>
      <path d="M35 15l-6 34"/>
    ''',
    "image": '''
      <rect x="13" y="16" width="38" height="32" rx="6"/>
      <circle cx="24" cy="26" r="3.4" fill="FG" stroke="none"/>
      <path d="M16 43l10-11 7 8 6-6 9 9"/>
    ''',
    "image-convert": '''
      <rect x="12" y="16" width="21" height="17" rx="4"/>
      <rect x="31" y="31" width="21" height="17" rx="4"/>
      <path d="M38 22h9m0 0-3-3m3 3-3 3M26 42h-9m0 0 3-3m-3 3 3 3"/>
    ''',
    "image-resize": '''
      <rect x="15" y="19" width="34" height="26" rx="4"/>
      <path d="M15 27V19h8M49 37v8h-8"/>
      <path d="M23 41l18-18M35 23h6v6M29 41h-6v-6"/>
    ''',
    "image-crop": '''
      <path d="M22 11v31a5 5 0 0 0 5 5h26"/>
      <path d="M11 22h31a5 5 0 0 1 5 5v26"/>
    ''',
    "image-watermark": '''
      <rect x="12" y="18" width="38" height="30" rx="6"/>
      <path d="M20 40l8-9 6 6 5-5 7 8"/>
      <path d="M45 11c3.5 4.5 5 7 5 9.5a5 5 0 0 1-10 0c0-2.5 1.5-5 5-9.5z" fill="FG" stroke="none"/>
    ''',
    "file": '''
      <path d="M11 21a5 5 0 0 1 5-5h12l5 6h15a5 5 0 0 1 5 5v20a5 5 0 0 1-5 5H16a5 5 0 0 1-5-5z"/>
      <path d="M20 34h24M20 42h16"/>
    ''',
    "file-rename": '''
      <path d="M21 12h17l8 8v32H21z"/>
      <path d="M38 12v8h8"/>
      <path d="M26 37l14-14 5 5-14 14-6 1z" fill="FG" stroke="none"/>
    ''',
    "file-hash": '''
      <path d="M21 12h17l8 8v32H21z"/>
      <path d="M38 12v8h8"/>
      <path d="M27 30h13M25 38h13M33 26l-2 17M40 26l-2 17"/>
    ''',
    "file-duplicate": '''
      <rect x="14" y="18" width="24" height="32" rx="5"/>
      <path d="M27 14h14a5 5 0 0 1 5 5v24"/>
      <path d="M21 30h11M21 38h8"/>
    ''',
    "network": '''
      <circle cx="32" cy="32" r="18"/>
      <path d="M14 32h36M32 14c6 5 9 11 9 18s-3 13-9 18c-6-5-9-11-9-18s3-13 9-18z"/>
    ''',
    "network-block": '''
      <circle cx="32" cy="32" r="17"/>
      <path d="M20 20l24 24"/>
      <path d="M20 32h24M32 20c5 4 7 8 7 12s-2 8-7 12"/>
    ''',
    "network-throttle": '''
      <path d="M14 40a18 18 0 1 1 36 0"/>
      <path d="M32 38l11-13"/>
      <circle cx="32" cy="38" r="3.2" fill="FG" stroke="none"/>
      <path d="M16 46h32"/>
    ''',
    "network-diagnostics": '''
      <path d="M11 33h8l5-11 8 22 6-15 4 9h10"/>
    ''',
    "network-speed": '''
      <path d="M13 42a19 19 0 1 1 38 0"/>
      <path d="M32 39l12-15"/>
      <path d="M44 24h7v7"/>
      <circle cx="32" cy="39" r="3" fill="FG" stroke="none"/>
    ''',
    "api": '''
      <rect x="11" y="16" width="42" height="32" rx="6"/>
      <path d="M21 26h12M21 34h20"/>
      <path d="M42 21l6 6-6 6"/>
    ''',
    "api-new": '''
      <rect x="11" y="19" width="34" height="28" rx="6"/>
      <path d="M44 12v12M38 18h12"/>
      <path d="M19 30h14M19 38h10"/>
    ''',
    "api-curl": '''
      <path d="M25 19l-9 13 9 13"/>
      <path d="M39 19l9 13-9 13"/>
      <path d="M28 39l8-14"/>
    ''',
    "search": '''
      <circle cx="28" cy="28" r="12"/>
      <path d="M37 37l11 11"/>
      <path d="M22 28h12M28 22v12"/>
    ''',
    "flutter": '''
      <path d="M16 34l18-18h10L26 34l8 8-8 8z"/>
      <path d="M34 42l10-10 8 12-8 8z"/>
    ''',
    "monitor": '''
      <rect x="11" y="17" width="42" height="28" rx="6"/>
      <path d="M17 38h8l4-9 6 14 4-7h8"/>
      <path d="M45 50v6M41 53h8"/>
      <path d="M47 7l1.8 3.6L52 12l-3.2 1.4L47 17l-1.8-3.6L42 12l3.2-1.4z" fill="FG" stroke="none"/>
    ''',
    "scene": '''
      <rect x="11" y="17" width="24" height="29" rx="5"/>
      <rect x="27" y="24" width="25" height="29" rx="5"/>
      <path d="M17 27h11M17 34h8"/>
      <path d="M37 32l6 6-6 6"/>
    ''',
    "scene-run": '''
      <path d="M25 18l18 14-18 14z" fill="FG" stroke="none"/>
      <path d="M13 22v20M51 22v20"/>
      <path d="M13 28l4-6-4-2M51 28l-4-6 4-2"/>
    ''',
    "system": '''
      <rect x="16" y="16" width="32" height="32" rx="7"/>
      <rect x="24" y="24" width="16" height="16" rx="4"/>
      <path d="M24 10v6M32 10v6M40 10v6M24 48v6M32 48v6M40 48v6M10 24h6M10 32h6M10 40h6M48 24h6M48 32h6M48 40h6"/>
    ''',
    "pin": '''
      <path d="M24 13h16l-2 15 8 8H18l8-8z"/>
      <path d="M32 36v16"/>
    ''',
    "hide": '''
      <rect x="11" y="16" width="42" height="32" rx="6"/>
      <path d="M20 24h24v16H20z"/>
      <path d="M14 50L50 14"/>
    ''',
    "restore": '''
      <rect x="11" y="16" width="42" height="32" rx="6"/>
      <path d="M32 42V24M24 32l8-8 8 8"/>
    ''',
    "clipboard": '''
      <rect x="15" y="17" width="34" height="36" rx="6"/>
      <rect x="24" y="11" width="16" height="10" rx="3"/>
      <path d="M23 32h18M23 40h12"/>
    ''',
    "terminal": '''
      <rect x="11" y="16" width="42" height="32" rx="6"/>
      <path d="M21 26l7 6-7 6M34 38h11"/>
    ''',
    "note": '''
      <path d="M19 12h26v40H19z"/>
      <path d="M19 12l-4 6h30l-4-6"/>
      <path d="M25 28h14M25 36h10"/>
    ''',
    "timer": '''
      <circle cx="32" cy="36" r="16"/>
      <path d="M32 36V26M32 36l8 5"/>
      <path d="M26 11h12M32 11v7"/>
    ''',
    "activity": '''
      <path d="M11 32h8l5-12 8 24 6-16 4 8h11"/>
    ''',
    "hello": '''
      <path d="M20 17h9a4 4 0 1 1 8 0h7v9a4 4 0 1 1 0 8v13H27a4 4 0 1 0-8 0h-7V30a4 4 0 1 1 0-8v-5z"/>
      <circle cx="24" cy="24" r="1.5" fill="FG" stroke="none"/>
    ''',
    "hello-quick": '''
      <rect x="16" y="17" width="30" height="34" rx="6"/>
      <rect x="24" y="11" width="14" height="9" rx="3"/>
      <path d="M23 31h16M23 39h10"/>
      <path d="M46 10l1.6 3.4L51 15l-3.4 1.6L46 20l-1.6-3.4L41 15l3.4-1.6z" fill="FG" stroke="none"/>
    ''',
    "hello-headless": '''
      <path d="M35 11L19 35h11l-2 18 17-25H33z" fill="FG" stroke="none"/>
    ''',
    "textkit": '''
      <path d="M15 19h34M32 19v30M22 49h20"/>
    ''',
    "text-base64": '''
      <path d="M24 18l-8 14 8 14M40 18l8 14-8 14"/>
      <path d="M27 40l10-16"/>
    ''',
    "text-url": '''
      <path d="M27 37l10-10"/>
      <path d="M24 42l-4 4a7 7 0 0 1-10-10l8-8a7 7 0 0 1 10 0"/>
      <path d="M40 22l4-4a7 7 0 0 1 10 10l-8 8a7 7 0 0 1-10 0"/>
    ''',
    "text-jwt": '''
      <rect x="11" y="20" width="42" height="24" rx="6"/>
      <path d="M19 32h13"/>
      <circle cx="43" cy="32" r="4"/>
      <path d="M29 13v9M33 11v13"/>
    ''',
    "text-date": '''
      <rect x="13" y="17" width="38" height="34" rx="6"/>
      <path d="M13 27h38M24 11v11M40 11v11"/>
      <rect x="24" y="35" width="7" height="7" rx="1.5" fill="FG" stroke="none"/>
    ''',
    "text-uuid": '''
      <rect x="15" y="15" width="34" height="34" rx="8"/>
      <circle cx="25" cy="25" r="2.6" fill="FG" stroke="none"/>
      <circle cx="39" cy="25" r="2.6" fill="FG" stroke="none"/>
      <circle cx="32" cy="32" r="2.6" fill="FG" stroke="none"/>
      <circle cx="25" cy="39" r="2.6" fill="FG" stroke="none"/>
      <circle cx="39" cy="39" r="2.6" fill="FG" stroke="none"/>
    ''',
    "text-sha": '''
      <path d="M21 12h17l8 8v32H21z"/>
      <path d="M38 12v8h8"/>
      <path d="M28 29h12M26 37h16M32 34v11"/>
    ''',
    "qr": '''
      <rect x="14" y="14" width="15" height="15" rx="2.5"/>
      <rect x="35" y="14" width="15" height="15" rx="2.5"/>
      <rect x="14" y="35" width="15" height="15" rx="2.5"/>
      <path d="M36 36h6v6h-6zM45 45h5v5h-5z" fill="FG" stroke="none"/>
      <path d="M19 19h5v5h-5zM40 19h5v5h-5zM19 40h5v5h-5z" fill="FG" stroke="none"/>
    ''',
    "password": '''
      <path d="M32 11l18 7v13c0 10-7 17-18 22-11-5-18-12-18-22V18z"/>
      <circle cx="32" cy="30" r="5"/>
      <path d="M32 35v10"/>
    ''',
}


def build_svg(key: str, dark: bool) -> str:
    light_c1, light_c2, dark_c1, dark_c2, style = PALETTES[key]
    c1, c2 = (dark_c1, dark_c2) if dark else (light_c1, light_c2)
    fg = "#ffffff"
    emblem = EMBLEMS[key].replace("FG", fg)
    shadow = ""
    extras = ""
    if style == "skeuo":
        shadow = '<rect x="4" y="6" width="56" height="56" rx="15" fill="#000" opacity="0.18"/>'
        extras = (
            '<rect x="7" y="7" width="50" height="26" rx="12" fill="url(#gloss)"/>'
            '<rect x="5" y="5" width="54" height="54" rx="14" fill="none" '
            'stroke="#fff" stroke-opacity="0.24" stroke-width="1.5"/>'
        )
    elif style == "glass":
        shadow = '<rect x="4" y="6" width="56" height="56" rx="15" fill="#000" opacity="0.14"/>'
        extras = (
            '<g clip-path="url(#tile)">'
            '<circle cx="18" cy="14" r="20" fill="#fff" opacity="0.22"/>'
            '<circle cx="52" cy="52" r="22" fill="#fff" opacity="0.12"/>'
            "</g>"
            '<rect x="5" y="5" width="54" height="54" rx="14" fill="none" '
            'stroke="#fff" stroke-opacity="0.5" stroke-width="1.6"/>'
            '<rect x="8" y="8" width="48" height="20" rx="10" fill="url(#gloss)"/>'
        )
    else:
        shadow = '<rect x="4" y="5.5" width="56" height="56" rx="15" fill="#000" opacity="0.10"/>'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="{c1}"/>
      <stop offset="1" stop-color="{c2}"/>
    </linearGradient>
    <linearGradient id="gloss" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity="0.5"/>
      <stop offset="1" stop-color="#fff" stop-opacity="0.04"/>
    </linearGradient>
    <clipPath id="tile"><rect x="4" y="4" width="56" height="56" rx="15"/></clipPath>
  </defs>
  {shadow}
  <rect x="4" y="4" width="56" height="56" rx="15" fill="url(#bg)"/>
  {extras}
  <g fill="none" stroke="{fg}" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round">
    {emblem}
  </g>
</svg>
'''


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    missing = set(PALETTES) ^ set(EMBLEMS)
    if missing:
        raise SystemExit(f"palette/emblem mismatch: {sorted(missing)}")
    for key in sorted(PALETTES):
        for dark, suffix in ((False, "light"), (True, "dark")):
            (OUT / f"{key}-{suffix}.svg").write_text(
                build_svg(key, dark), encoding="utf-8", newline="\n"
            )
    print(f"generated {len(PALETTES) * 2} icons in {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
