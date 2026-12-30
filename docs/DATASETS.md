# Open Micro-Surface & Material Dataset Catalog

MapSynth grows photorealistic, resolution-invariant materials from physical simulation and
math — **never** by shipping raw photo scans or SEM/micro-CT image stacks. External public
datasets are distilled **offline** via `mapsynth distill` ([`src/distill.rs`](../src/distill.rs)) into
compact ~1 KB plain-text `.mstat 1` profiles (`MicroStats`: slope moments including raw
Pearson kurtosis, 16-bin azimuth and 8-bin tilt histograms, 8 relief quantiles, 4 dyadic
octave variances, and 5-level torus Minkowski functionals `V, S, χ`).

> **Zero raw scans committed.** Only `.mstat` numeric summaries with explicit `# source:` and
> `# license:` provenance headers belong in the repository or `fits/` directory.

---

## 1. Provenance & License Policy

Every scan **must** have a license tag: `--license <TAG>`, or `license` in a manifest.
`mapsynth distill` rejects unknown, missing, or proprietary tags with a non-zero exit code.

Allowed license tags:

| Tag | Policy |
| --- | --- |
| `CC0`, `Public-Domain` | Unrestricted statistical distillation and target profiles. |
| `CC-BY-4.0`, `CC-BY-3.0` | Allowed; preserve exact citation/DOI in `--source`. |
| `MIT`, `MPL-2.0`, `Apache-2.0`, `BSD-3-Clause` | Allowed; preserve repo/paper identifier in `--source`. |
| `Academic-NonCommercial-Warn` | Allowed for **research validation only**; emits a stderr warning and embeds `# warning:` in the `.mstat` header. Never copy or redistribute raw scans. |

---

## 2. Dataset Catalog by Scale & Role

### A. Macro PBR / SVBRDF & Measured Optical Scattering

| Dataset | Scale / Modality | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`gvecchio/MatSynth`** | cm–m; ~4K–6K PBR tiles (basecolor, height, normal, roughness, metallic) | `CC0` / `CC-BY-4.0` (verify per entry) | `trace.rs`, `solid.rs`, `earth.rs`, `ab.rs` |
| **`ambientCG`** | cm–m; seamless PBR materials (height/disp, OpenGL normal, roughness) | `CC0` | `trace.rs`, `earth.rs`, `solid.rs`, `ab.rs` |
| **`EPFL RGL BRDF`** | Measured anisotropic/isotropic spectral BRDF lobes | `BSD-3-Clause` / `CC-BY-4.0` | `crystal.rs`, `weave_micro.rs`, `pcb.rs` |
| **`MERL BRDF`** | 100 isotropic measured materials (dense θh/θd tables) | `Academic-NonCommercial-Warn` | GGX / glint calibration sanity checks |
| **`Bonn BTF`** | Bidirectional Texture Functions (mesostructure parallax + shadowing) | `Academic-NonCommercial-Warn` | `carpet.rs`, `weave_micro.rs`, `horizon.rs` |

### B. Nanite-Class / Macro-Relief 3D Scans

| Dataset | Scale / Modality | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`V3Geo`** | cm–100 m; geological outcrop photogrammetry meshes (fracture planes, bedding) | `CC-BY-4.0` | `crystal.rs`, `earth.rs`, `rock.rs`, `Iguazu::Grist` |
| **`OpenTopography`** | m–km; LiDAR DEMs & high-res surface rasters | `Public-Domain` / `CC-BY-4.0` | `earth.rs`, `rock.rs`, `horizon.rs` |
| **Poly Haven 3D** | cm–m; studio-scanned assets & seamless PBR ground/bark/rock tiles | `CC0` | `trace.rs`, `earth.rs`, `solid.rs`, `ab.rs` |

### C. SEM & Micro-CT (Sub-Millimetre to Nanometre)

| Dataset | Scale / Modality | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`Digital Rocks Portal`** | µm–mm; porous rock/sandstone micro-CT volumes & slices (Minkowski `V, S, χ`) | `CC-BY-4.0` / `CC0` (per project) | `crystal.rs`, `earth.rs`, `Iguazu::Grist` |
| **`cigRockSEM`** | nm–µm; rock fracture & mineral grain SEM micrographs | `CC-BY-4.0` | `crystal.rs`, `Iguazu::Grist` |
| **`FeM` (`10.5281/zenodo.5014700`)** | µm; fractured metal / cleavage & grain-boundary SEM | `CC-BY-4.0` | `crystal.rs`, `solid.rs` |
| **Bentheimer multi-res micro-CT** | µm–mm; multi-resolution sandstone pore networks (dyadic cascade check) | `CC-BY-4.0` | `crystal.rs`, `earth.rs`, octave variance validation |
| **`Voxel51/OD_MetalDAM`** | µm; metallography / alloy grain & defect SEM | `CC-BY-4.0` | `crystal.rs`, `solid.rs`, `pcb.rs` (solder/copper) |
| **`HCCI`** | µm; high-resolution crystalline / composite imaging | `Academic-NonCommercial-Warn` | `crystal.rs`, kurtosis & facet sharpness tests |
| **`NFFA-Europe`** | nm–µm; SEM nanometrology / surface morphology benchmark | `CC-BY-4.0` | `crystal.rs`, `pcb.rs`, `weave_micro.rs` |

### D. Textile & Wood Microstructure

| Dataset | Scale / Modality | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`Cornell ctcloth`** | µm–mm; yarn-level micro-CT volumes (twist, ply geometry, fiber density) | `Academic-NonCommercial-Warn` | `weave_micro.rs`, `carpet.rs` |
| **`KTH-TIPS2`** | mm–cm; multi-scale material/fabric reflectance & relief under varying illumination | `Academic-NonCommercial-Warn` | `weave_micro.rs`, `carpet.rs`, `solid.rs` |
| **`InsideWood`** | µm–mm; hardwood/softwood anatomical cross-sections (vessels, rays, growth rings) | `Academic-NonCommercial-Warn` | `solid.rs` (ring/pore structure) |

### E. Electronics & PCB Inspection

| Dataset | Scale / Modality | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`FPIC`** | mm–cm; fine-grained PCB component & trace layout imagery | `CC-BY-4.0` | `pcb.rs` (FR-4 weave, solder mask, copper, silk) |
| **`DeepPCB`** | 0.1–10 mm; aligned defect-free / defect PCB pairs (open, short, mousebite, spur) | `MIT` | `pcb.rs` (defect topology & Euler `χ` checks) |
| **`HRIPCB`** | 0.1–10 mm; high-resolution PCB inspection & defect classes | `CC-BY-4.0` | `pcb.rs` (edge sharpness & trace width statistics) |

### F. Clean-Room Procedural Formula Reference Bank

| Reference | Scope / Notable Studies | License Tag | Primary MapSynth Target |
| --- | --- | --- | --- |
| **`gokayfem/glsl-studies`** | 1,000 pure procedural GLSL ES 3.00 studies (**clean-room procedural formula reference bank**, MIT — compatible with MPL-2.0 with attribution): `minerals/` (pyrite cubes, bismuth hopper, labradorite), `electronics/` (PCB solder mask & silicon wafer diffraction), `granular/` (sea salt flakes, coffee grounds, dried clay), `textiles/` (leno weave, needle felt, velvet) | `MIT` | `crystal.rs`, `pcb.rs`, `earth.rs`, `weave_micro.rs`, `carpet.rs` |

---

## 3. Dataset-to-Engine Mapping

| MapSynth Engine / System | Role | Consumed Datasets | Key `.mstat` Metrics |
| --- | --- | --- | --- |
| `src/crystal.rs` | 3D cleavage crystals, gravel, obsidian & fracture facets | `cigRockSEM`, `FeM`, `Digital Rocks Portal`, Bentheimer micro-CT, `V3Geo`, `HCCI`, `NFFA-Europe`, `gokayfem/glsl-studies` (`minerals/`) | High slope kurtosis (`> 4.0`), positive upper-threshold Euler `χ`, flat tilt peaks |
| `Iguazu::Grist` | GPU clump-to-grain expansion (`GristGrainDescriptor`) | `Digital Rocks Portal`, Bentheimer micro-CT, `cigRockSEM`, `V3Geo` | Grain radius, aspect, cleavage plane count, Minkowski porosity `V(t)` |
| `src/pcb.rs` | FR-4 glass-weave, copper traces, solder mask, silk & defects | `FPIC`, `DeepPCB`, `HRIPCB`, `Voxel51/OD_MetalDAM`, `NFFA-Europe`, `gokayfem/glsl-studies` (`electronics/`) | Orthogonal 4-bin azimuth anisotropy, crisp step kurtosis, Euler `χ` defect shifts |
| `src/weave_micro.rs` | Micro-CT twisted yarn plies, crimp & anisotropic weave | `Cornell ctcloth`, `KTH-TIPS2`, `Bonn BTF`, `EPFL RGL BRDF`, `gokayfem/glsl-studies` (`textiles/`) | Strong 2/4-way azimuth anisotropy, dual-band octave variance |
| `src/carpet.rs` | Knotted pile tufts, dye drift & worn paths | `Bonn BTF`, `KTH-TIPS2`, `Cornell ctcloth`, `gokayfem/glsl-studies` (`textiles/`) | Tilt distribution (tuft lean), relief quantiles, roughness mean/std |
| `src/earth.rs` | Stratified soil, roots, subsoil, mud & cracked clay | `ambientCG`, `gvecchio/MatSynth`, Poly Haven 3D, `OpenTopography`, `Digital Rocks Portal`, `gokayfem/glsl-studies` (`granular/`) | Negative mid-threshold Euler `χ` (connected crack/pore networks), dyadic octaves |
| `src/solid.rs` | Through-body volumetric materials (wood, gypsum, metal, stone) | `InsideWood`, `Voxel51/OD_MetalDAM`, `FeM`, `ambientCG`, `gvecchio/MatSynth` | Cross-scale octave variance, slope skew, roughness spread |
| `src/trace.rs` | Vector-traced stone/masonry silhouettes & colour meshes | Poly Haven 3D, `ambientCG`, `gvecchio/MatSynth` | Relief quantiles, Minkowski perimeter `S`, azimuth alignment |

---

## 4. Distillation Commands (`mapsynth distill`)

`mapsynth distill` reads `PGM` (`P2`/`P5`), `PPM` (`P3`/`P6`), `PFM` (`Pf`/`PF`), `RAW` little-endian
`f32`, `CSV`, `PNG`, and `JPEG`. Build it with `--features scans` to read `TIFF`, `BMP`, and `WebP`
as well. A `TIFF` may hold 8 or 16-bit grey or RGB, or 32-bit grey (whole numbers up to 65535, or
floats). `mapsynth distill --help` lists every flag.

It does not read `OpenEXR`, nor roughness packed into one picture with other maps (`_arm`): save the
green channel of that by itself. Poly Haven packs many normal and roughness maps as `OpenEXR`, but has
all of them as `PNG` and `JPG` too. Without a roughness map, roughness is guessed from the slopes, and
a `# note:` in the profile says so.

A `RAW` file holds one map and nothing else: no header, and no more slices. `--width` and `--height-px`
count for all `RAW` maps of a material. A `CSV` file has one line for each row of the map, with commas
in between, and no numbers of rows or columns. Lists of `x,y,z` points are not maps, and a normal map
cannot be a `CSV`.

Height maps stored as pictures go from 0 (black) to 1 (white), and 1 counts as one metre. Say how deep
the relief is with `--height-scale-m`, or with `height_scale_m` in a manifest: without it, the slopes
come out many times too steep. `PFM`, `RAW`, `CSV`, and float `TIFF` files that hold metres need none.
The depths in the commands below are examples.

In `PNG` and `TIFF` files, white is 255 with 8 bits and 65535 with 16 bits or 32-bit whole numbers,
however dark the map is. A grey 8-bit map saved as 16 or 32-bit whole numbers, but not scaled up,
comes out 257 times too low: multiply its values by 257 first. Terrain saved in whole metres with 16
or 32 bits needs `--height-scale-m 65535`. Numbers in `PFM`, `RAW`, `CSV`, or float `TIFF` files are
taken as they are: if they come from a picture, divide them by 255 or 65535 first. Roughness goes from
0 to 1, and what lies outside is cut off.

Mark gaps as NaN or infinity, in `PFM`, `RAW`, `CSV`, or float `TIFF` files: a number such as -9999
counts as a height. In a `CSV` file, cells between two numbers are gaps as well if they are empty or
start with `#`, and so are whole lines of them with as many cells as the map is wide, unless all they
hold is a comment in the first cell, with blanks or small letters in it (`# lost,,,`, but not
`#N/A,,,`). At either end of a line or of the file they do not count, and a first row with many of them
can be refused, as numbers of columns look like that: write `nan` there. Gaps in heights and roughness
are left out of all numbers, and a map with too many of them is refused. If there still are some once
the map is halved, a `# note:` says how many. In normal maps they count as level ground.

If nobody states the depth, guess it low and measure the height map alone, then the normal map alone
(not one that leans, see below), both with the right `--size-m` and with `--max-dim 0`. The guess times
the first `slope` number of the normal map, divided by that of the height map, is a rough estimate, and
rather too deep: for the four scans in `docs/maxvalue/holo-beyond-nanite/real_fits` it is 1.3 to 1.6
times the depth used there.

### Self-Demo (Zero External Data)

Synthesizes the four canonical reference profiles (`sine`, `faceted_crystal`, `cracked_clay`,
`weave_grid`) and prints a compact summary table:

```sh
cargo run --release -- distill --self-demo --out out_mstat/
cargo run --release -- distill --self-demo --format json --out out_mstat/ --summary out_mstat/summary.json
```

### Single Material (Height + Normal + Roughness)

```sh
cargo run --release -- distill \
  --name rock_face_04 \
  --size-m 1.5 \
  --height /path/to/rock_face_04_height.pgm \
  --height-scale-m 0.06 \
  --normal /path/to/rock_face_04_nor_gl.ppm \
  --rough  /path/to/rock_face_04_rough.pgm \
  --source "polyhaven:rock_face_04" \
  --license CC0 \
  --out fits/rock_face_04.mstat

# TIFF slices need the `scans` feature
cargo run --release --features scans -- distill \
  --name fem_fracture_01 \
  --size-m 0.0002 \
  --height /path/to/FeM_slice.tif \
  --height-scale-m 0.00002 \
  --source "doi:10.5281/zenodo.5014700" \
  --license CC-BY-4.0 \
  --out fits/fem_fracture_01.mstat

# RAW little-endian float32 heightfield (requires explicit --width and --height-px)
cargo run --release -- distill \
  --name bentheimer_slice \
  --size-m 0.002 \
  --height /path/to/bentheimer.f32 \
  --width 512 --height-px 512 \
  --source "digital-rocks:bentheimer-multires" \
  --license CC-BY-4.0 \
  --out fits/bentheimer_slice.mstat
```

### Batch Directory or Manifest Mode

```sh
# Auto-discovers *_height/*_disp, *_nor_gl/*_normal, *_rough/*_roughness tiles. Each subfolder is
# one material, however deep its maps lie; loose files are grouped by name. All get the same size
# and depth. DirectX normal maps (*_nor_dx, *_NormalDX) are turned round. Of several files for one
# map, PFM, RAW and CSV count before TIFF, TIFF before PGM and PNG, and those before JPG. Of one
# extension, the first by path counts. A CSV whose name goes on, such as S12_height_stats.csv, only
# counts if it holds a map of 8 texels or more a side, or if the material has no other height map and
# no normal map but OpenEXR. A warning names the files not used, but not OpenEXR beside one used for
# the same map, nor the second of two normal maps that differ only in OpenGL and DirectX.
cargo run --release -- distill \
  --batch /path/to/ambientcg_subset/ \
  --size-m 1.0 \
  --height-scale-m 0.05 \
  --source "ambientCG" \
  --license CC0 \
  --out out_mstat/ \
  --format md \
  --summary out_mstat/summary.md

# Or drive exact per-material physical sizes and depths, DOIs, and licenses via manifest.json
cargo run --release -- distill \
  --batch /path/to/manifest.json \
  --out out_mstat/ \
  --format json
```

In a batch, `--linearize-normal` counts for every normal map. If the sRGB warning names only some of
them, use the flag on those alone, or set `"linearize_normal": true` for them in a manifest. What an
entry says itself counts more than the flag.

A normal map that leans as a whole gets a warning, too. That is right for shingles and the like, whose
parts all lean one way. If the surface is level, the map is at fault: `azimuth` and `tilt` are off then,
and without a height map `slope` and the guessed roughness as well. Take its mean slope out first.

Example `manifest.json`:

```json
{
  "entries": [
    {
      "name": "deeppcb_trace_pair",
      "size_m": 0.02,
      "height": "deeppcb/00041_mask.pgm",
      "height_scale_m": 0.000035,
      "source": "github:tangsanli5201/DeepPCB",
      "license": "MIT"
    },
    {
      "name": "cornell_ctcloth_linen",
      "size_m": 0.008,
      "height": "ctcloth/linen_height.pfm",
      "source": "cornell:ctcloth",
      "license": "Academic-NonCommercial-Warn"
    }
  ]
}
```

An entry needs a `name` and a `height` or `normal` map. It can also hold `rough`, `size_m`,
`height_scale_m`, `linearize_normal`, `width` and `height_px` (for `RAW` files), `source`, and
`license`. Other keys are refused. Paths start from the folder of the manifest.

### Verification

```sh
cargo test --release --test distill
cargo test --release --features scans --test distill # TIFF, BMP, and WebP too
```
