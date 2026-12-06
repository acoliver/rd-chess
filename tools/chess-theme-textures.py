#!/usr/bin/env python3
"""Deterministic material-art pipeline for the Chess board themes.

Reads the bundled source atlas assets/themes/source/material-swatches.jpg
(walnut top-left, maple top-right, deep blue-teal ceramic bottom-left,
ivory ceramic bottom-right) and derives every material texture the theme
needs, writing PNGs under assets/themes/. Random choices use a fixed seed
for each output. Reruns in the same Python environment are byte-identical.

Board atlas layout: rank 0 is the first stored row, matching the RGBA
texel order in src/textures.rs and the board mesh UVs (file/8, rank/8).
Dark squares are walnut, light squares are maple; the porcelain theme
swaps in blue-teal/ivory ceramic tiles over the same checker.

Usage (requires NumPy and Pillow):
    python3 tools/chess-theme-textures.py
"""
import hashlib
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SOURCE_ATLAS = ROOT / "assets" / "themes" / "source" / "material-swatches.jpg"
OUT_ROOT = ROOT / "assets" / "themes"

BOARD_PX = 2048          # 8x8 atlas, 256 px per square
PIECE_PX = 256           # piece albedo, matches scene.rs 256px slots
FRAME_PX = 512           # board frame UV texture, whole frame maps 0..1

# Quadrant positions in the 2x2 generated atlas.
QUADRANTS = {
    "walnut": (0, 0),
    "maple": (0, 1),
    "blue_ceramic": (1, 0),
    "ivory_ceramic": (1, 1),
}

# Mean-luminance targets applied before grading contrast (0..255).
LUM_TARGETS = {"walnut": 62.0, "maple": 182.0, "blue_ceramic": 70.0, "ivory_ceramic": 212.0}


def rng_stream(name: str) -> np.random.Generator:
    """Deterministic per-purpose RNG derived from a digest, never global state."""
    seed = int.from_bytes(hashlib.sha256(b"chess-theme-textures/" + name.encode()).digest()[:8], "big")
    return np.random.default_rng(seed)


def load_quadrants(atlas: np.ndarray) -> dict:
    h, w = atlas.shape[:2]
    if h % 2 or w % 2:
        raise ValueError(f"source atlas must be evenly divisible: {atlas.shape}")
    quads = {}
    for name, (qr, qc) in QUADRANTS.items():
        y0, x0 = qr * (h // 2), qc * (w // 2)
        quads[name] = atlas[y0:y0 + h // 2, x0:x0 + w // 2].astype(np.float64)
    return quads


def lum(a: np.ndarray) -> np.ndarray:
    return a[..., 0] * 0.2126 + a[..., 1] * 0.7152 + a[..., 2] * 0.0722


def tone_correct(patch: np.ndarray, target_mean: float) -> np.ndarray:
    """Scale toward a target mean luminance, keeping the patch's own contrast."""
    scale = target_mean / max(lum(patch).mean(), 1e-6)
    return np.clip(patch * scale, 0, 255)


def crop_tile(source: np.ndarray, rng, size: int, *, cross_grain=False) -> np.ndarray:
    """Choose a continuous section of source grain for each physical tile."""
    height, width = source.shape[:2]
    y = rng.integers(0, height - size + 1)
    x = rng.integers(0, width - size + 1)
    tile = source[y:y + size, x:x + size]
    if cross_grain:
        tile = np.rot90(tile)
    if rng.integers(0, 2):
        tile = np.rot90(tile, 2)
    return tile


def bevel(tile: np.ndarray, px: int, dark: bool) -> np.ndarray:
    """Subtle edge shading so each square reads as an individually cut tile,
    mirroring the separately marble-cut squares the Rust board uses."""
    h, w = tile.shape[:2]
    ramp = np.ones((h, w), dtype=np.float64)
    for i in range(px):
        t = (i + 1) / (px + 1)
        shade = 0.88 + 0.12 * t if dark else 0.93 + 0.07 * t
        ramp[i, :] = np.minimum(ramp[i, :], shade)
        ramp[h - 1 - i, :] = np.minimum(ramp[h - 1 - i, :], shade)
        ramp[:, i] = np.minimum(ramp[:, i], shade)
        ramp[:, w - 1 - i] = np.minimum(ramp[:, w - 1 - i], shade)
    return tile * ramp[..., None]


def make_board(quads: dict) -> np.ndarray:
    cell = BOARD_PX // 8
    rng = rng_stream("board")
    # Cross-grain between dark and light reads as traditional parquet.
    # Each square is its own strip cut from the full quadrant, so no two
    # same-color squares on the board are pixel-identical.
    dark_pool = tone_correct(quads["walnut"], LUM_TARGETS["walnut"])
    light_pool = tone_correct(quads["maple"], LUM_TARGETS["maple"])
    board = np.zeros((BOARD_PX, BOARD_PX, 3), dtype=np.float64)
    for rank in range(8):
        for file in range(8):
            if (file + rank) % 2 == 0:
                tile = crop_tile(dark_pool, rng, cell)
                tile = bevel(tile, 3, True)
            else:
                tile = crop_tile(light_pool, rng, cell, cross_grain=True)
                tile = bevel(tile, 2, False)
            y0 = rank * cell
            x0 = file * cell
            board[y0:y0 + cell, x0:x0 + cell] = tile
    return np.clip(board, 0, 255).astype(np.uint8)


def soften_glaze(tile: np.ndarray) -> np.ndarray:
    """Ceramic has less grain than wood: damp the source texture toward a
    smooth glaze but keep some hand-thrown variation, no analytic noise."""
    blurred = np.asarray(
        Image.fromarray(tile.astype(np.uint8)).filter(ImageFilter.GaussianBlur(2.0))
    ).astype(np.float64)
    return tile * 0.35 + blurred * 0.65


def throw_lines(tile: np.ndarray, rng) -> np.ndarray:
    """Faint wheel-throwing lines on ceramic: a few soft dark bands, wrapped
    so surfaces have no seam."""
    h, w, _ = tile.shape
    out = tile.copy()
    for _ in range(5):
        y = int(rng.integers(0, h))
        width = int(rng.integers(1, 3))
        depth = 0.02 + 0.01 * rng.random()
        for dy in range(-width, width + 1):
            yy = (y + dy) % h
            out[yy] *= 1.0 - depth * (1.0 - abs(dy) / (width + 1))
    return np.clip(out, 0, 255)


def make_porcelain_board(quads: dict) -> np.ndarray:
    """Ceramic board: same 8x8 atlas, blue-teal/ivory glazed tiles. Each
    square is an individually glazed cut so no two same-color squares are
    pixel-identical."""
    cell = BOARD_PX // 8
    rng = rng_stream("porcelain-board")
    blue_pool = tone_correct(quads["blue_ceramic"], LUM_TARGETS["blue_ceramic"])
    ivory_pool = tone_correct(quads["ivory_ceramic"], LUM_TARGETS["ivory_ceramic"])
    board = np.zeros((BOARD_PX, BOARD_PX, 3), dtype=np.float64)
    for rank in range(8):
        for file in range(8):
            if (file + rank) % 2 == 0:
                tile = crop_tile(blue_pool, rng, cell)
                tile = bevel(soften_glaze(tile), 2, True)
            else:
                tile = crop_tile(ivory_pool, rng, cell)
                tile = bevel(soften_glaze(tile), 2, False)
            y0 = rank * cell
            x0 = file * cell
            board[y0:y0 + cell, x0:x0 + cell] = tile
    return np.clip(board, 0, 255).astype(np.uint8)


def make_piece_texture(quads: dict, kind: str) -> np.ndarray:
    """Piece albedo at PIECE_PX. Wood pieces carry vertical grain strips;
    ceramic pieces are glazed with faint throw lines."""
    rng = rng_stream(f"piece/{kind}")
    if kind == "walnut":
        src = tone_correct(quads["walnut"], LUM_TARGETS["walnut"] * 1.3)
        out = crop_tile(src, rng, PIECE_PX, cross_grain=True)
    elif kind == "maple":
        src = tone_correct(quads["maple"], LUM_TARGETS["maple"])
        out = crop_tile(src, rng, PIECE_PX, cross_grain=True)
    elif kind == "blue_ceramic":
        src = tone_correct(quads["blue_ceramic"][:PIECE_PX, :PIECE_PX], LUM_TARGETS["blue_ceramic"])
        out = throw_lines(soften_glaze(src), rng)
    else:  # ivory_ceramic
        src = tone_correct(quads["ivory_ceramic"][:PIECE_PX, :PIECE_PX], LUM_TARGETS["ivory_ceramic"])
        out = throw_lines(soften_glaze(src), rng)
    return np.clip(out, 0, 255).astype(np.uint8)


def make_frame(quads: dict, theme: str) -> np.ndarray:
    """Frame UV texture: the frame mesh maps every face 0..1, so the whole
    image is one continuous piece of material. Walnut theme frames in a
    darker walnut; porcelain theme frames in near-black glazed ceramic."""
    rng = rng_stream(f"frame/{theme}")
    def sized(name):
        image = Image.fromarray(quads[name].astype(np.uint8))
        return np.asarray(image.resize((FRAME_PX, FRAME_PX), Image.Resampling.BICUBIC), dtype=np.float64)

    if theme == "walnut":
        src = tone_correct(sized("walnut"), LUM_TARGETS["walnut"] * 0.7)
        out = np.rot90(src)
    else:
        src = tone_correct(sized("blue_ceramic"), 34.0)
        out = throw_lines(soften_glaze(src), rng)
    # Slight vignette so the rim reads as a border against the play field.
    h, w = out.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    r = np.sqrt(((xx - w / 2) / (w / 2)) ** 2 + ((yy - h / 2) / (h / 2)) ** 2) / math.sqrt(2)
    out = out * (1.0 - 0.12 * r ** 2)[..., None]
    return np.clip(out, 0, 255).astype(np.uint8)


def save_png(array: np.ndarray, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(array).save(path, optimize=False, compress_level=9)


def check_board(board: np.ndarray, label: str) -> None:
    """Verify the checker and that each square has its own texture cut."""
    cell = BOARD_PX // 8
    darks, lights = [], []
    cuts = set()
    for rank in range(8):
        for file in range(8):
            y0 = rank * cell
            x0 = file * cell
            tile = board[y0:y0 + cell, x0:x0 + cell]
            digest = hashlib.sha256(tile.tobytes()).digest()
            if digest in cuts:
                raise AssertionError(f"{label} repeats a texture cut at file {file}, rank {rank}")
            cuts.add(digest)
            (darks if (file + rank) % 2 == 0 else lights).append(lum(tile).mean())
    if max(darks) >= min(lights):
        raise AssertionError(f"{label} parity lost: dark max {max(darks):.1f} >= light min {min(lights):.1f}")
    print(f"{label}: {len(cuts)} distinct squares; darkest light {min(lights):.1f} > lightest dark {max(darks):.1f}")


def main() -> int:
    if not SOURCE_ATLAS.is_file():
        print(f"missing generated source atlas: {SOURCE_ATLAS}", file=sys.stderr)
        return 1
    source = np.asarray(Image.open(SOURCE_ATLAS).convert("RGB"))
    quads = load_quadrants(source)

    walnut_board = make_board(quads)
    porcelain_board = make_porcelain_board(quads)
    check_board(walnut_board, "walnut board")
    check_board(porcelain_board, "porcelain board")

    outputs = {
        OUT_ROOT / "walnut" / "board-atlas.png": walnut_board,
        OUT_ROOT / "walnut" / "frame.png": make_frame(quads, "walnut"),
        OUT_ROOT / "porcelain" / "board-atlas.png": porcelain_board,
        OUT_ROOT / "porcelain" / "frame.png": make_frame(quads, "porcelain"),
        OUT_ROOT / "walnut" / "pieces" / "dark.png": make_piece_texture(quads, "walnut"),
        OUT_ROOT / "walnut" / "pieces" / "light.png": make_piece_texture(quads, "maple"),
        OUT_ROOT / "porcelain" / "pieces" / "dark.png": make_piece_texture(quads, "blue_ceramic"),
        OUT_ROOT / "porcelain" / "pieces" / "light.png": make_piece_texture(quads, "ivory_ceramic"),
    }
    for path, array in outputs.items():
        save_png(array, path)
        print(f"wrote {path.relative_to(ROOT)} ({array.shape[1]}x{array.shape[0]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())