#!/usr/bin/env python3
"""Generate assets/th06-rs.svg (the TH06 launcher icon) deterministically.

The icon follows the same rounded-square emblem style as the th07/th08/th09
icons: a night-sky gradient, one large central motif, and a few small accents.
Here the motif is the Scarlet Devil Mansion silhouetted against the scarlet
moon, with crimson mist and a couple of bats.
"""

from pathlib import Path

W = H = 256
C = 128  # center x
MOON_Y = 106
MOON_R = 68


def star(x: float, y: float, r: float, opacity: float) -> str:
    """Four-point sparkle with a soft diamond shape."""
    inner = r * 0.26
    return (
        f'    <path d="M{x:g} {y - r:g} '
        f'L{x + inner:g} {y - inner:g} L{x + r:g} {y:g} '
        f'L{x + inner:g} {y + inner:g} L{x:g} {y + r:g} '
        f'L{x - inner:g} {y + inner:g} L{x - r:g} {y:g} '
        f'L{x - inner:g} {y - inner:g} Z" opacity="{opacity:g}"/>'
    )


def bat(x: float, y: float, s: float, rot: float, opacity: float) -> str:
    """Small stylized bat silhouette centered at (x, y)."""
    return (
        f'    <path d="M0 1 C-3 -3 -7 -5 -12 -3 C-9 -2 -8 0 -8 2 '
        f'C-5 1 -2 2 0 4 C2 2 5 1 8 2 C8 0 9 -2 12 -3 '
        f'C7 -5 3 -3 0 1 Z" '
        f'transform="translate({x:g} {y:g}) rotate({rot:g}) scale({s:g})" '
        f'opacity="{opacity:g}"/>'
    )


def window(x: float, y: float, w: float, h: float) -> str:
    return (
        f'    <rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" '
        f'rx="{min(w, h) / 2:g}"/>'
    )


def build_svg() -> str:
    stars = [
        star(48, 54, 7, 0.85),
        star(208, 48, 5, 0.75),
        star(214, 150, 4, 0.55),
        star(42, 146, 4, 0.5),
    ]
    star_dots = [
        (74, 38, 1.8, 0.7),
        (150, 34, 1.5, 0.55),
        (196, 92, 1.7, 0.5),
        (62, 112, 1.5, 0.45),
        (182, 182, 1.6, 0.4),
        (36, 92, 1.4, 0.4),
    ]
    bats = [
        bat(84, 86, 0.9, -12, 0.8),
        bat(174, 72, 0.7, 10, 0.75),
        bat(188, 126, 0.52, -8, 0.65),
    ]
    windows = [
        window(76, 164, 6, 11),
        window(78, 184, 6, 10),
        window(170, 164, 6, 11),
        window(168, 184, 6, 10),
        window(98, 186, 5, 9),
        window(149, 186, 5, 9),
        window(122, 198, 12, 20),
    ]
    star_paths = "\n".join(stars + [
        f'    <circle cx="{x:g}" cy="{y:g}" r="{r:g}" opacity="{opacity:g}"/>'
        for x, y, r, opacity in star_dots
    ])
    bat_paths = "\n".join(bats)
    window_paths = "\n".join(windows)

    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="TH06 — Touhou 06: the Embodiment of Scarlet Devil.">
  <title>TH06 — 東方紅魔郷 ～ the Embodiment of Scarlet Devil.</title>
  <defs>
    <linearGradient id="night" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#120a26"/>
      <stop offset="0.52" stop-color="#260a20"/>
      <stop offset="1" stop-color="#430b22"/>
    </linearGradient>
    <radialGradient id="horizon" cx="50%" cy="84%" r="58%">
      <stop offset="0" stop-color="#ff4b5e" stop-opacity="0.34"/>
      <stop offset="0.6" stop-color="#c41f40" stop-opacity="0.12"/>
      <stop offset="1" stop-color="#c41f40" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="moonGlow" cx="50%" cy="50%" r="50%">
      <stop offset="0" stop-color="#ff5464" stop-opacity="0.55"/>
      <stop offset="0.52" stop-color="#d51c3c" stop-opacity="0.22"/>
      <stop offset="1" stop-color="#d51c3c" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="scarletMoon" cx="37%" cy="31%" r="72%">
      <stop offset="0" stop-color="#ffe0d0"/>
      <stop offset="0.24" stop-color="#ff8f80"/>
      <stop offset="0.56" stop-color="#e3273f"/>
      <stop offset="0.84" stop-color="#9e102e"/>
      <stop offset="1" stop-color="#5c0920"/>
    </radialGradient>
    <linearGradient id="castle" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#2d0c21"/>
      <stop offset="1" stop-color="#0e040c"/>
    </linearGradient>
    <linearGradient id="roof" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#4a1230"/>
      <stop offset="1" stop-color="#1d0716"/>
    </linearGradient>
    <linearGradient id="mist" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ff9aa0" stop-opacity="0"/>
      <stop offset="0.6" stop-color="#ec5266" stop-opacity="0.32"/>
      <stop offset="1" stop-color="#ffc0b4" stop-opacity="0.58"/>
    </linearGradient>
    <clipPath id="frame">
      <rect x="8" y="8" width="240" height="240" rx="44"/>
    </clipPath>
  </defs>

  <rect x="8" y="8" width="240" height="240" rx="44" fill="url(#night)"/>

  <g clip-path="url(#frame)">
    <rect x="8" y="8" width="240" height="240" fill="url(#horizon)"/>

    <!-- Scarlet moon -->
    <circle cx="{C}" cy="{MOON_Y}" r="94" fill="url(#moonGlow)"/>
    <circle cx="{C}" cy="{MOON_Y}" r="{MOON_R}" fill="url(#scarletMoon)"/>
    <circle cx="{C}" cy="{MOON_Y}" r="{MOON_R}" fill="none" stroke="#ffc4b8" stroke-width="1.5" opacity="0.4"/>
    <path d="M{C - 55} {MOON_Y - 25} A60 60 0 0 1 {C + 4} {MOON_Y - 58}" fill="none" stroke="#fff0e6" stroke-width="2" stroke-linecap="round" opacity="0.32"/>

    <!-- Night sky accents -->
    <g fill="#ffefe4">
{star_paths}
    </g>
    <g fill="#260919">
{bat_paths}
    </g>

    <!-- Crimson mist behind the mansion -->
    <path d="M6 196 C50 182 86 208 128 196 C170 184 204 208 250 192 L250 250 L6 250 Z" fill="url(#mist)" opacity="0.7"/>

    <!-- Scarlet Devil Mansion silhouette -->
    <g fill="url(#roof)">
      <path d="M128 60 Q122 100 100 128 H156 Q134 100 128 60 Z"/>
      <path d="M80 106 L61 149 H99 Z"/>
      <path d="M176 106 L157 149 H195 Z"/>
    </g>
    <g fill="url(#castle)">
      <rect x="112" y="126" width="32" height="96" rx="1"/>
      <rect x="68" y="147" width="24" height="75" rx="1"/>
      <rect x="164" y="147" width="24" height="75" rx="1"/>
      <rect x="88" y="176" width="28" height="46" rx="1"/>
      <rect x="140" y="176" width="28" height="46" rx="1"/>
      <rect x="50" y="196" width="156" height="26" rx="2"/>
      <circle cx="128" cy="58" r="3.2"/>
      <circle cx="80" cy="104" r="2.5"/>
      <circle cx="176" cy="104" r="2.5"/>
    </g>

    <!-- Lit windows and clock tower face -->
    <g fill="#ffd07a">
{window_paths}
    </g>
    <circle cx="128" cy="140" r="9.5" fill="#ffe8ae" stroke="#7d252b" stroke-width="2"/>
    <path d="M128 140 V133.5 M128 140 L132.5 142.5" fill="none" stroke="#46101a" stroke-width="1.8" stroke-linecap="round"/>

    <!-- Low mist veil over the mansion base -->
    <path d="M6 224 C46 213 86 233 128 221 C170 210 206 233 250 218 L250 250 L6 250 Z" fill="#ffd6c8" opacity="0.13"/>
  </g>

  <rect x="8" y="8" width="240" height="240" rx="44" fill="none" stroke="#ff8a94" stroke-width="2" opacity="0.28"/>
</svg>
'''


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "assets" / "th06-rs.svg"
    out.write_text(build_svg(), encoding="utf-8")
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
