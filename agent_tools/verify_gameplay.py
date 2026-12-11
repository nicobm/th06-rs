#!/usr/bin/env python3
"""End-to-end live Wayland/Vulkan (+ OpenGL/Mesa Zink fallback) verification
for th06-rs using real Touhou 06 assets.

Usage:
    python3 agent_tools/verify_gameplay.py /path/to/touhou6_folder
"""

from __future__ import annotations

import os
import struct
import subprocess
import sys
import zlib
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
BINARY = REPO_ROOT / "target" / "debug" / "th06"


def resolve_default_assets_dir() -> Path | None:
    if env_dir := os.environ.get("TH06_ASSETS_DIR"):
        return Path(env_dir)
    if xdg_data := os.environ.get("XDG_DATA_HOME"):
        candidate = Path(xdg_data) / "th06-rs"
    elif home := os.environ.get("HOME"):
        candidate = Path(home) / ".local" / "share" / "th06-rs"
    else:
        return None
    return candidate if candidate.exists() else None


def decode_png_rgb(path: Path) -> tuple[int, int, bytes]:
    raw = path.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos = 8
    width = height = bit_depth = color_type = 0
    idat_chunks: list[bytes] = []
    while pos + 8 <= len(raw):
        length = struct.unpack(">I", raw[pos : pos + 4])[0]
        ctype = raw[pos + 4 : pos + 8]
        cdata = raw[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, _, _, _ = struct.unpack(">IIBBBBB", cdata)
        elif ctype == b"IDAT":
            idat_chunks.append(cdata)
        elif ctype == b"IEND":
            break

    if bit_depth != 8 or color_type not in (2, 6):
        raise ValueError(f"{path}: unsupported PNG format depth={bit_depth} type={color_type}")
    bpp = 3 if color_type == 2 else 4
    stride = width * bpp
    decompressed = zlib.decompress(b"".join(idat_chunks))

    rgb = bytearray(width * height * 3)
    prev_row = bytes(stride)
    in_pos = 0
    for y in range(height):
        ftype = decompressed[in_pos]
        in_pos += 1
        scan = bytearray(decompressed[in_pos : in_pos + stride])
        in_pos += stride
        if ftype == 1:
            for i in range(bpp, stride):
                scan[i] = (scan[i] + scan[i - bpp]) & 0xFF
        elif ftype == 2:
            for i in range(stride):
                scan[i] = (scan[i] + prev_row[i]) & 0xFF
        elif ftype == 3:
            for i in range(stride):
                left = scan[i - bpp] if i >= bpp else 0
                scan[i] = (scan[i] + ((left + prev_row[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                a = scan[i - bpp] if i >= bpp else 0
                b = prev_row[i]
                c = prev_row[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                scan[i] = (scan[i] + pr) & 0xFF
        elif ftype != 0:
            raise ValueError(f"{path}: unsupported filter {ftype}")

        out_base = y * width * 3
        if bpp == 3:
            rgb[out_base : out_base + width * 3] = scan
        else:
            for x in range(width):
                rgb[out_base + x * 3 : out_base + x * 3 + 3] = scan[x * 4 : x * 4 + 3]
        prev_row = bytes(scan)
    return width, height, bytes(rgb)


def image_stats(rgb: bytes) -> dict[str, float]:
    n_pixels = len(rgb) // 3
    non_black = 0
    luma_sum = 0
    colors: set[int] = set()
    # Sample every 4th pixel for speed while remaining exact on coarse geometry
    for i in range(0, len(rgb), 3):
        r, g, b = rgb[i], rgb[i + 1], rgb[i + 2]
        if r > 8 or g > 8 or b > 8:
            non_black += 1
        luma_sum += (r * 299 + g * 587 + b * 114) // 1000
        if len(colors) < 4096:
            colors.add((r << 16) | (g << 8) | b)
    return {
        "non_black_pct": 100.0 * non_black / max(n_pixels, 1),
        "mean_luma": luma_sum / max(n_pixels, 1),
        "distinct_colors_sampled": len(colors),
    }


def diff_pct(rgb_a: bytes, rgb_b: bytes) -> float:
    assert len(rgb_a) == len(rgb_b)
    changed = 0
    n_pixels = len(rgb_a) // 3
    for i in range(0, len(rgb_a), 3):
        if (
            abs(rgb_a[i] - rgb_b[i])
            + abs(rgb_a[i + 1] - rgb_b[i + 1])
            + abs(rgb_a[i + 2] - rgb_b[i + 2])
            > 15
        ):
            changed += 1
    return 100.0 * changed / max(n_pixels, 1)


def run_case(
    name: str,
    assets_dir: Path,
    dump_path: Path,
    dump_at: int,
    exit_after: int,
    script_keys: str = "",
    backend: str | None = None,
) -> tuple[int, str]:
    if dump_path.exists():
        dump_path.unlink()
    env = os.environ.copy()
    env.setdefault("WAYLAND_DISPLAY", "wayland-0")
    env.setdefault("XDG_RUNTIME_DIR", "/run/user/1000")
    env["TH06_ASSETS_DIR"] = str(assets_dir)
    env["TH06_FAST_BOOT"] = "1"
    env["TH06_NO_AUDIO"] = "1"
    env["TH06_DUMP_FRAME"] = str(dump_path)
    env["TH06_DUMP_AT_FRAME"] = str(dump_at)
    env["TH06_EXIT_AFTER_FRAMES"] = str(exit_after)
    if script_keys:
        env["TH06_SCRIPT_KEYS"] = script_keys
    else:
        env.pop("TH06_SCRIPT_KEYS", None)
    if backend:
        env["TH06_BACKEND"] = backend
    else:
        env.pop("TH06_BACKEND", None)

    proc = subprocess.run(
        [str(BINARY)],
        cwd=str(assets_dir),
        env=env,
        capture_output=True,
        text=True,
        timeout=90,
    )
    combined = proc.stdout + "\n" + proc.stderr
    info_lines = [
        line for line in combined.splitlines()
        if "GPU adapter:" in line or "panic" in line.lower()
    ]
    info = " | ".join(info_lines)
    print(f"[{name}] exit={proc.returncode} dump={dump_path} ({info})")
    if proc.returncode != 0:
        print(combined[-1200:])
    return proc.returncode, combined


def main() -> int:
    assets_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else resolve_default_assets_dir()
    if not BINARY.exists():
        print(f"Missing binary {BINARY}; run cargo build --bin th06 first.", file=sys.stderr)
        return 2
    if assets_dir is None or not assets_dir.exists():
        print(
            "Missing assets directory. Pass `/path/to/touhou6_folder`, set TH06_ASSETS_DIR, "
            "or install assets to ~/.local/share/th06-rs first.",
            file=sys.stderr,
        )
        return 2

    title_png = Path("/tmp/th06_test_title.png")
    menu_base_png = Path("/tmp/th06_test_menu_base.png")
    menu_png = Path("/tmp/th06_test_menu_down.png")
    stage_png = Path("/tmp/th06_test_stage1.png")
    gl_png = Path("/tmp/th06_test_gl.png")

    rc, _ = run_case("title_vulkan", assets_dir, title_png, dump_at=75, exit_after=80)
    assert rc == 0 and title_png.exists(), "title_vulkan failed"
    w, h, title_rgb = decode_png_rgb(title_png)
    assert (w, h) == (800, 600), f"expected 800x600, got {w}x{h}"
    t_stats = image_stats(title_rgb)
    print("  title stats:", t_stats)
    assert t_stats["non_black_pct"] > 15.0, f"title looks blank: {t_stats}"
    assert t_stats["distinct_colors_sampled"] >= 200, f"title has too few colors: {t_stats}"

    rc, _ = run_case(
        "menu_open_vulkan",
        assets_dir,
        menu_base_png,
        dump_at=105,
        exit_after=110,
        script_keys="45-48:shoot",
    )
    assert rc == 0 and menu_base_png.exists(), "menu_open_vulkan failed"
    _, _, menu_base_rgb = decode_png_rgb(menu_base_png)

    rc, _ = run_case(
        "menu_down_vulkan",
        assets_dir,
        menu_png,
        dump_at=105,
        exit_after=110,
        script_keys="45-48:shoot,85-90:down",
    )
    assert rc == 0 and menu_png.exists(), "menu_down_vulkan failed"
    _, _, menu_rgb = decode_png_rgb(menu_png)
    menu_diff = diff_pct(menu_base_rgb, menu_rgb)
    print(f"  menu diff vs open menu: {menu_diff:.2f}%")
    assert menu_diff > 0.3, f"down key had no visible effect on menu ({menu_diff:.2f}%)"

    rc, _ = run_case(
        "stage1_vulkan",
        assets_dir,
        stage_png,
        dump_at=460,
        exit_after=465,
        script_keys="45-48:shoot,85-88:shoot,175-178:shoot,230-233:shoot,270-273:shoot,350-455:shoot,350-395:right,395-455:up",
    )
    assert rc == 0 and stage_png.exists(), "stage1_vulkan failed"
    _, _, stage_rgb = decode_png_rgb(stage_png)
    s_stats = image_stats(stage_rgb)
    stage_diff = diff_pct(title_rgb, stage_rgb)
    print("  stage1 stats:", s_stats, f"diff vs title={stage_diff:.2f}%")
    assert s_stats["non_black_pct"] > 20.0, f"stage1 looks blank: {s_stats}"
    assert stage_diff > 15.0, f"stage1 did not leave title screen ({stage_diff:.2f}%)"

    rc_gl, stderr_gl = run_case(
        "gl_zink_fallback",
        assets_dir,
        gl_png,
        dump_at=60,
        exit_after=65,
        backend="gl",
    )
    assert rc_gl == 0 and "panic" not in stderr_gl.lower(), f"gl_fallback panicked: {stderr_gl[-400:]}"
    assert gl_png.exists(), "gl_fallback did not produce PNG"
    gw, gh, gl_rgb = decode_png_rgb(gl_png)
    assert (gw, gh) == (800, 600), f"gl_fallback expected 800x600, got {gw}x{gh}"
    gl_stats = image_stats(gl_rgb)
    print("  gl_fallback stats:", gl_stats)
    assert gl_stats["non_black_pct"] > 15.0, f"gl_fallback looks blank: {gl_stats}"

    print("ALL GAMEPLAY CHECKS PASSED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
