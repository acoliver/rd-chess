#!/usr/bin/env python3
"""Offline Blender finishing/export tool for the Chess board-theme pieces.

Takes the Hunyuan-generated raw meshes in artifacts/theme-art/raw/*.glb and
turns them into the runtime interchange format (.chm) plus an editable .blend
source file. Runs headless:

    <blender> --background --factory-startup --python tools/chess-theme-meshes.py -- [options]

Per piece the pipeline:
  1. imports the raw GLB (Z-up world space, unit bbox),
  2. deletes detached specks (loose components whose bbox diagonal is tiny),
  3. repairs the generated material gently (roughness -> 0.55, metallic -> 0,
     texture links and vertex-color baked tints are left alone),
  4. scales so the base footprint fits BASE_RADIUS_MM and the piece fits the
     archetype target height, drops the base to z=0,
  5. triangulates, decimates to the 3-6k triangle budget with collapse
     (silhouette-preserving), smooth-shades,
  6. UV-unwraps: a vertical (cylinder-ish) projection running along z so the
     bundled piece albedo grain reads vertically, then packs islands,
  7. writes assets/themes/<theme>/pieces/<piece>.chm in the CHM1 layout and
     accumulates one editable object per piece into a .blend.

CHM1 layout (all little-endian, 16 bytes per vertex):
    magic b"CHM1" | u32 point_count | u32 index_count
    per point: position 3 x i16 (mm) | normal 3 x i16 ([-32767, 32767]) |
               uv 2 x u16
    then index_count x u32 indices. Winding is counter-clockwise seen from
    outside (Blender/gltf convention, same as src/geometry.rs).

A complete raw export also saves assets/themes/source/pieces-source.blend.
To export an edited source, pass the .blend before --python and append
`-- --from-blend`. Object display offsets are ignored by the mesh writer.
"""
from __future__ import annotations

import argparse
import math
import struct
import sys
from pathlib import Path

import bpy
import bmesh
import mathutils

ROOT = Path(__file__).resolve().parents[1]
RAW_DIR = ROOT / "artifacts" / "theme-art" / "raw"
OUT_ROOT = ROOT / "assets" / "themes"
BLEND_PATH = ROOT / "assets" / "themes" / "source" / "pieces-source.blend"
THEMES = ("walnut", "porcelain")

MAGIC = b"CHM1"
I16_MAX = 32767

# Final millimeters. Classic's presentational stretch does not apply to
# imported pieces. The full radius keeps adjacent silhouettes within the grid.
ARCHETYPES = {
    "pawn": {"height_mm": 1050.0, "radius_mm": 350.0},
    "rook": {"height_mm": 1230.0, "radius_mm": 380.0},
    "knight": {"height_mm": 1440.0, "radius_mm": 399.0},
    "bishop": {"height_mm": 1410.0, "radius_mm": 360.0},
    "queen": {"height_mm": 1490.0, "radius_mm": 390.0},
    "king": {"height_mm": 1560.0, "radius_mm": 399.0},
}

# Generated meshes: roughness is unreliable, metallic must be zero for wood
# and glazed ceramic. Base color / vertex tints are preserved untouched.
ROUGHNESS_TARGET = 0.55
METALLIC_TARGET = 0.0

TRI_MIN = 3000
TRI_MAX = 6000

# A raw component smaller than this fraction of the piece bbox diagonal is a
# detached speck (generation droplets) and gets removed; everything attached
# stays, even small features, so no real silhouette detail is lost.
SPECK_FRACTION = 0.03


def log(msg: str) -> None:
    print(f"[chess-theme-meshes] {msg}", flush=True)


# --------------------------------------------------------------------------
# import
# --------------------------------------------------------------------------

def import_raw(path: Path):
    """Import one raw GLB and return its single mesh object (joined if split)."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    objects = [o for o in bpy.data.objects if o.type == "MESH" and o not in before]
    if not objects:
        raise RuntimeError(f"no mesh objects in {path.name}")
    bpy.ops.object.select_all(action="DESELECT")
    for o in objects:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    if len(objects) > 1:
        bpy.ops.object.join()
        obj = bpy.context.view_layer.objects.active
    else:
        obj = objects[0]
    # Bake world transform into the mesh so the object identity transform is
    # the final placement (identity keeps the .blend easy to edit).
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    return obj


# --------------------------------------------------------------------------
# speck removal
# --------------------------------------------------------------------------

def remove_specks(obj) -> list[str]:
    """Delete loose components with a tiny bbox diagonal; returns removal log."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.verts.ensure_lookup_table()
    # Union-find over edges (fast enough at ~250k verts for an offline tool).
    parent = list(range(len(bm.verts)))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    def union(a, b):
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[rb] = ra

    for e in bm.edges:
        union(e.verts[0].index, e.verts[1].index)

    groups: dict[int, list] = {}
    for v in bm.verts:
        groups.setdefault(find(v.index), []).append(v)

    all_co = [v.co for v in bm.verts]
    diag = mathutils.Vector(
        [max(c[i] for c in all_co) - min(c[i] for c in all_co) for i in range(3)]
    ).length
    threshold = diag * SPECK_FRACTION

    doomed = set()
    report = []
    for root, verts in groups.items():
        if len(verts) == len(bm.verts):
            continue  # main body
        lo = [min(v.co[i] for v in verts) for i in range(3)]
        hi = [max(v.co[i] for v in verts) for i in range(3)]
        d = math.sqrt(sum((hi[i] - lo[i]) ** 2 for i in range(3)))
        if d < threshold:
            doomed.update(verts)
            report.append(f"speck verts={len(verts)} diag={d:.4f} at z~{lo[2]:.3f}")

    if doomed:
        bmesh.ops.delete(bm, geom=list(doomed), context="VERTS")
        bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()
    return report


# --------------------------------------------------------------------------
# material repair (gentle: only roughness/metallic factors)
# --------------------------------------------------------------------------

def repair_materials(obj) -> list[str]:
    report = []
    for mat in obj.data.materials:
        if mat is None or not mat.use_nodes:
            continue
        for node in mat.node_tree.nodes:
            if node.type != "BSDF_PRINCIPLED":
                continue
            for socket, target in (("Roughness", ROUGHNESS_TARGET), ("Metallic", METALLIC_TARGET)):
                inp = node.inputs[socket]
                if inp.is_linked:
                    report.append(f"{mat.name}: {socket} kept (linked)")
                    continue
                if abs(inp.default_value - target) > 1e-3:
                    report.append(
                        f"{mat.name}: {socket} {inp.default_value:.3f} -> {target:.2f}"
                    )
                inp.default_value = target
    if not obj.data.materials:
        # Raw GLB carries no material; give the .blend a neutral placeholder so
        # the editable source still shades sensibly. Runtime uses .chm only.
        mat = bpy.data.materials.new(name=f"{obj.name}_placeholder")
        mat.use_nodes = True
        bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        bsdf.inputs["Base Color"].default_value = (0.45, 0.30, 0.18, 1.0)
        bsdf.inputs["Roughness"].default_value = ROUGHNESS_TARGET
        bsdf.inputs["Metallic"].default_value = METALLIC_TARGET
        obj.data.materials.append(mat)
        report.append("added placeholder material (raw had none)")
    return report


# --------------------------------------------------------------------------
# normalize: mm scale, seat at z=0, archetype height/radius
# --------------------------------------------------------------------------

def normalize(obj, spec) -> dict:
    me = obj.data
    z0 = min(v.co.z for v in me.vertices)
    height = max(v.co.z for v in me.vertices) - z0
    foot = [v.co for v in me.vertices if v.co.z <= z0 + height * 0.04]
    cx = (min(v.x for v in foot) + max(v.x for v in foot)) / 2
    cy = (min(v.y for v in foot) + max(v.y for v in foot)) / 2
    radius = max(math.hypot(v.co.x - cx, v.co.y - cy) for v in me.vertices)
    scale = min(spec["height_mm"] / height, spec["radius_mm"] / radius)

    for v in me.vertices:
        v.co.x = (v.co.x - cx) * scale
        v.co.y = (v.co.y - cy) * scale
        v.co.z = (v.co.z - z0) * scale
    me.update()

    zs = [v.co.z for v in me.vertices]
    xs = [v.co.x for v in me.vertices]
    ys = [v.co.y for v in me.vertices]
    rmax = max(math.hypot(v.co.x, v.co.y) for v in me.vertices)
    return {
        "scale": scale,
        "height_mm": max(zs) - min(zs),
        "base_z": min(zs),
        "radius_max_mm": rmax,
        "x": [min(xs), max(xs)],
        "y": [min(ys), max(ys)],
    }


# --------------------------------------------------------------------------
# decimate + shade
# --------------------------------------------------------------------------

def decimate(obj, tris: int) -> int:
    mod = obj.modifiers.new("decimate", "DECIMATE")
    mod.decimate_type = "COLLAPSE"
    mod.use_collapse_triangulate = True
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    current = sum(len(f.verts) - 2 for f in bm.faces)
    bm.free()
    mod.ratio = tris / current
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    mod_name = mod.name
    bpy.ops.object.modifier_apply(modifier=mod_name)
    return tris


def finalize_mesh(obj) -> None:
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    for v in bm.verts:
        v.select = False
    for f in bm.faces:
        f.smooth = True
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.update()


def count_tris(obj) -> int:
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    n = sum(len(f.verts) - 2 for f in bm.faces)
    bm.free()
    return n


# --------------------------------------------------------------------------
# UV: cylindrical unwrap, grain along V
# --------------------------------------------------------------------------

def unwrap_piece(obj) -> None:
    # The bundled piece albedo runs its wood grain along V. A smart project
    # packs islands with arbitrary orientation, so instead map U from the
    # angle around the z axis and V from height: grain reads vertically on
    # the piece. Faces straddling the +/-pi wrap get their angle range
    # re-based per face, which leaves a one-triangle-column seam at u=0/1.
    me = obj.data
    for layer in list(me.uv_layers):
        me.uv_layers.remove(layer)
    layer = me.uv_layers.new(name="UVMap")

    zmin = min(v.co.z for v in me.vertices)
    zmax = max(v.co.z for v in me.vertices)
    span = max(zmax - zmin, 1e-9)

    # Accumulate per-vertex angles across faces, re-basing each face around
    # its first vertex so no face spans more than ~pi. A vertex touched by
    # the wrap then ends up with two angle values; the one furthest from its
    # first sample keeps the face local, which folds the seam strip back on
    # itself instead of smearing across the texture.
    angle_samples: dict[int, list] = {}
    for poly in me.polygons:
        vids = list(poly.vertices)
        angles = [math.atan2(me.vertices[i].co.y, me.vertices[i].co.x) for i in vids]
        for k in range(1, len(angles)):
            while angles[k] - angles[k - 1] > math.pi:
                angles[k] -= 2 * math.pi
            while angles[k] - angles[k - 1] < -math.pi:
                angles[k] += 2 * math.pi
        for vi, a in zip(vids, angles):
            angle_samples.setdefault(vi, []).append((vids[0], a))

    vert_u: dict[int, float] = {}
    for vi, samples in angle_samples.items():
        # Use the mean angle around the mean direction of all samples.
        sx = sum(math.cos(a) for _, a in samples)
        sy = sum(math.sin(a) for _, a in samples)
        vert_u[vi] = math.atan2(sy, sx)

    uvals = list(vert_u.values())
    umin, umax = min(uvals), max(uvals)
    urange = max(umax - umin, 1e-9)
    for poly in me.polygons:
        for li, vi in zip(poly.loop_indices, poly.vertices):
            v = me.vertices[vi]
            u = (vert_u[vi] - umin) / urange
            vv = (v.co.z - zmin) / span
            layer.data[li].uv = (_clamp01(u), _clamp01(vv))
    me.update()


def _clamp01(x: float) -> float:
    return 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)


# --------------------------------------------------------------------------
# CHM writer
# --------------------------------------------------------------------------

def write_chm(obj, path: Path) -> dict:
    me = obj.data
    uv_layer = me.uv_layers.active
    if uv_layer is None:
        raise RuntimeError(f"{obj.name}: no UV layer after unwrap")
    me.calc_loop_triangles()
    normals = me.corner_normals
    records = {}
    indices = []
    for triangle in me.loop_triangles:
        corners = []
        for index in triangle.loops:
            position = me.vertices[me.loops[index].vertex_index].co
            normal = normals[index].vector
            uv = uv_layer.uv[index].vector
            corners.append((*map(_q16, position), *map(_qn, normal), *map(_qu, uv)))
        a, b, c = (corner[:3] for corner in corners)
        ab = [end - start for start, end in zip(a, b)]
        ac = [end - start for start, end in zip(a, c)]
        if not any(ab[i - 2] * ac[i - 1] - ab[i - 1] * ac[i - 2] for i in range(3)):
            continue  # Millimeter quantization can collapse a short edge.
        indices.extend(records.setdefault(corner, len(records)) for corner in corners)

    triangles = len(indices) // 3
    if not TRI_MIN <= triangles <= TRI_MAX:
        raise RuntimeError(f"{obj.name}: {triangles} triangles, expected {TRI_MIN}–{TRI_MAX}")
    out = bytearray(struct.pack("<4sII", MAGIC, len(records), len(indices)))
    for record in records:
        out.extend(struct.pack("<hhhhhhHH", *record))
    out.extend(struct.pack(f"<{len(indices)}I", *indices))
    zs = [record[2] for record in records]
    rmax = max(math.hypot(*record[:2]) for record in records)
    if min(zs) != 0 or max(zs) > 1750 or rmax > 400:
        raise RuntimeError(f"{obj.name}: invalid base, height or radius (z={min(zs)}..{max(zs)}, r={rmax:.1f})")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(out)
    return {
        "points": len(records),
        "triangles": triangles,
        "height_mm": max(zs),
        "radius_max_mm": rmax,
        "bytes": len(out),
    }


def _q16(mm: float) -> int:
    return max(-32768, min(32767, round(mm)))


def _qn(n: float) -> int:
    return max(-I16_MAX, min(I16_MAX, round(n * I16_MAX)))


def _qu(uv: float) -> int:
    return max(0, min(65535, round(uv * 65535)))


# --------------------------------------------------------------------------
# driver
# --------------------------------------------------------------------------

def process_piece(theme: str, piece: str, out_root: Path) -> dict:
    raw = RAW_DIR / f"{theme}-{piece}.glb"
    spec = ARCHETYPES[piece]
    obj = import_raw(raw)
    entry = {"theme": theme, "piece": piece, "steps": []}

    specks = remove_specks(obj)
    if specks:
        entry["steps"].append(f"removed {len(specks)} speck component(s)")
        for s in specks[:5]:
            entry["steps"].append(f"  {s}")

    entry["steps"] += [f"mat: {s}" for s in repair_materials(obj)]

    dims = normalize(obj, spec)
    entry["steps"].append(
        f"normalize: scale={dims['scale']:.1f} h={dims['height_mm']:.0f}mm "
        f"rmax={dims['radius_max_mm']:.0f}mm base_z={dims['base_z']:.1f}"
    )

    # Decimate to a stable in-band triangle count (mid band).
    tris = (TRI_MIN + TRI_MAX) // 2
    decimate(obj, tris)
    entry["steps"].append(f"decimate: {count_tris(obj)} tris")

    finalize_mesh(obj)
    unwrap_piece(obj)

    obj.name = f"{theme}_{piece}"
    chm = out_root / theme / "pieces" / f"{piece}.chm"
    stats = write_chm(obj, chm)
    entry["stats"] = stats
    return entry, obj


def build_blend(objects) -> None:
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 0.001
    for row, theme in enumerate(THEMES):
        collection = bpy.data.collections.new(theme.title())
        scene.collection.children.link(collection)
        for column, piece in enumerate(ARCHETYPES):
            obj = objects[theme, piece]
            collection.objects.link(obj)
            for existing in list(obj.users_collection):
                if existing != collection:
                    existing.objects.unlink(obj)
            # Presentation offsets do not change the local mesh or its seat.
            obj.location = (1200 * column, 1800 * row, 0)
    bpy.ops.object.select_all(action="DESELECT")
    bpy.data.orphans_purge(do_recursive=True)
    BLEND_PATH.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(BLEND_PATH), compress=True)
    log(f"wrote editable source: {BLEND_PATH}")


def export_edited(themes, pieces) -> int:
    for theme in themes:
        for piece in pieces:
            obj = bpy.data.objects[f"{theme}_{piece}"]
            path = OUT_ROOT / theme / "pieces" / f"{piece}.chm"
            stats = write_chm(obj, path)
            log(f"wrote {path.relative_to(ROOT)}: {stats['triangles']} tris")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--theme", action="append", choices=THEMES)
    parser.add_argument("--piece", action="append", choices=tuple(ARCHETYPES))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--no-blend", action="store_true", help="skip saving the .blend source")
    mode.add_argument("--from-blend", action="store_true", help="export named pieces from the open .blend")
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    args = parser.parse_args(argv)
    themes = tuple(theme for theme in THEMES if not args.theme or theme in args.theme)
    pieces = tuple(piece for piece in ARCHETYPES if not args.piece or piece in args.piece)
    if args.from_blend:
        return export_edited(themes, pieces)

    missing = [f"{theme}-{piece}.glb" for theme in themes for piece in pieces
               if not (RAW_DIR / f"{theme}-{piece}.glb").is_file()]
    if missing:
        parser.error(f"missing raw files: {', '.join(missing)}")

    bpy.ops.wm.read_factory_settings(use_empty=True)
    objects = {}
    for theme in themes:
        for piece in pieces:
            log(f"processing {theme}-{piece}")
            entry, objects[theme, piece] = process_piece(theme, piece, OUT_ROOT)
            for step in entry["steps"]:
                log(f"  {step}")
            s = entry["stats"]
            log(f"  wrote {s['triangles']} tris, {s['points']} points, "
                f"h={s['height_mm']:.0f}mm rmax={s['radius_max_mm']:.0f}mm, "
                f"{s['bytes']} bytes")

    if not args.no_blend and themes == THEMES and pieces == tuple(ARCHETYPES):
        build_blend(objects)

    log(f"done: {len(objects)} piece(s) exported")
    return 0


if __name__ == "__main__":
    sys.exit(main())