# Chess appearance sources

Walnut is a turned wooden set with maple and walnut squares. Porcelain uses faceted pieces and blue and ivory tiles. Classic keeps the original marble set.

The reference sheets and material swatch are original generated images for this project. The piece references were cropped into one image per archetype and run through the local Hunyuan3D 2mv full model with the background removed, seed 0 and octree resolution 320. The raw scans are intermediate files. The game meshes are exported from the Blender cleanup, with the bases seated at zero and UVs for the theme textures.

The scene uses right-handed Z-up millimeters. Each piece origin is centered at the base; the game places that origin on the square. The board spans −4,000 to +4,000 mm along X and Y, with the playing surface at Z = 50 mm. Styles use the same square centers and piece seating plane.

Run `python3 tools/chess-theme-textures.py` from a Python environment with Pillow and NumPy to rebuild the textures from `material-swatches.jpg`.

To rebuild the game meshes from the intermediate scans in `artifacts/theme-art/raw`, run:

```sh
blender --background --factory-startup --python-exit-code 4 \
  --python tools/chess-theme-meshes.py -- --no-blend
```

The exporter writes CHM1 files under each style's `pieces/` directory. Each vertex includes its position, normal and UV; the exporter keeps distinct vertex records across UV seams. Omit `-- --no-blend` to save the cleaned meshes as `pieces-source.blend` as well.

To edit a piece, open `pieces-source.blend` and change its mesh in Edit Mode. Keep the base centered and seated at local Z = 0. The two rows in the scene are for inspection; the exporter ignores object transforms. Keep the object names, then re-export from the saved `.blend`:

```sh
blender --background assets/themes/source/pieces-source.blend --python-exit-code 4 \
  --python tools/chess-theme-meshes.py -- --from-blend
```

Add `--theme walnut --piece pawn` after `--from-blend` to re-export just the Walnut pawn.
