# Recko GX subcrate — scope

Replace Aurora's C++ GX layer with a Rust one built on Recko's, so the
Dusklight core can eventually compile to wasm and present zero-copy
through Repose's wgpu device.

Home is the fork, not a vendored crate: `mlm-games/recko`,
cloned at `~/Documents/Repos/recko`). A vendored copy inside repame
would sever upstream history, mix GPL-3 into repame's MPL-2.0
workspace, and duplicate the `host`/`mmio` types. In the fork the GX
work evolves beside the code it modifies; repame depends on recko the
way it depends on repose/renamite.

Status: P0+P1 done and verified on a real Android phone. The game
boots and renders the title demo through recko (commit history in
`mlm-games/recko`): GX_AURORA packets (array bases, sized/indexed
draws, copy state) are handled in the processor drain; J3D vertex
arrays are little-endian (flag on the packet) and decoded as such;
EFB copies never write back to RAM in shim mode (Aurora semantics,
GPU cache only); fog is implemented (BP decode, draw state, shader,
range adjustment); present is async (double-buffered capture, no
blocking polls, game thread owns drains/snapshots). The shim builds
scalar-only (Cranelift JIT feature off: device-loss correlation on
Adreno, scalar path is the long-term decode); depth peeks are
synchronous reads behind a 100ms same-point cache. Line/point
expansion is implemented CPU-side in the processor (BP 0x22 sizes,
Aurora's screen-space math applied to `pos_view` via the projection
diagonal). Recko-gxapi gained external-device injection and an EFB
texture accessor (`recko_gx_set_external_device`,
`recko_gx_efb_texture`, `recko_gx_copy_efb_to_texture`) for a
same-process Rust host to present GPU-side with no readback. Host
linkage is done: recko-gxapi is linked into the Rust host
(`libmain.so`, SONAME set; the bridge carries a DT_NEEDED on it),
core init is gated on the shared device existing, and the viewport
samples the EFB texture directly in `paint` (FIT letterbox per
`AuroraSetViewportPolicy`). Offscreen framebuffers
(`GXCreateFrameBuffer`/`GXRestoreFrameBuffer`) render to cached
per-size targets; EFB copies are cached by exact
dest+dims+format with explicit dst dims; `GXPeekZ` reads the
latest 30 Hz async depth snapshot (0 when none), matching Aurora.
Known defects:
the sky dome renders black/white by segment (inputs verified sane:
verts, colors, texgen, fog; culling and alpha-discard ruled out by
experiment; suspect is the dome's bump-stage TEV chain), the horse
model shades blown-white/spotted, and long runs intermittently lose
the Adreno device. Next: P2 parity harness against the Aurora
oracle, screenshot-diffed per scene.

## Why

Aurora is C++ on Dawn + SDL: native-only, and in the Repose host every
frame pays a GPU→CPU readback plus two CPU copies plus a CPU→GPU upload.
Recko's GX is Rust on wgpu, already proven in the browser
(`crates/web`, wgpu + winit-web). One wgpu device end to end removes the
readback structurally instead of optimizing around it.

License: Recko is GPL-3, Dusklight is CC0. Combined work is GPL-3.
Accepted.

## TP's GX surface (game code, `src/`)

158 distinct `GX*` functions called. By family: Set\* 63, Get\* 14,
Init\* 12, Tex\* 11, Position\* 9, Load\* 6, metrics Read/Clear/Set 15,
Tev\* 4, Draw\* 3, rest singletons.

What matters in that list:

- Core draw path dominates call volume: `GXSetVtxDesc` (151),
  `GXSetVtxAttrFmt` (148), `GXPosition*`, `GXTexCoord*`, `GXBegin/End`
  (84/82), `GXCallDisplayList`.
- TEV is everywhere: `GXSetTevColor/Order/ColorOp/AlphaOp/ColorIn/
  AlphaIn/KColor/KonstSel/Indirect` — indirect texturing included
  (`GXSetNumIndStages`, `GXSetIndTexMtx`).
- Texture objects are first-class: `GXInitTexObj/CI/LOD`,
  `GXInitTlutObj/Data`, `GXLoadTexObj/Tlut`, `GXCopyTex`,
  `GXInvalidateTexAll`, copy clamp/filter, tex-copy src/dst.
- Lighting/channel state: `GXSetNumChans`, `GXSetChanCtrl`,
  `GXLoadLightObjImm`, `GXInitLight*` (6 variants), amb/mat colors.
- Fog (`GXSetFog`, `GXSetFogRangeAdj`), blend, z-mode/compare, cull,
  scissor/viewport/projection, clip mode — all standard BP/XF state.
- 14 `GXGet*` queries the shim must answer from mirrored state:
  projection, scissor, viewport, texobj dims/wrap/tlut, Y-scale,
  fifo base/size, num XFB lines, current thread.
- Metric/debug/fifo-object surface (`GXRead*Metric`, `GXSet*Metric`,
  `GXClear*Metric`, `GXPush/PopDebugGroup`, `GXSetVerify*`,
  `GXGetCurrentGXThread`, `GXSetDrawDoneCallback`,
  `GXSetDrawSyncCallback`, `GXWaitDrawDone`, `GXDrawDone`,
  `GXFlush`, `GXAbortFrame`): no-ops or immediate-drain equivalents in
  a source-level shim. `GXPeekZ` needs an EFB depth readback hook.
- `GXCreateFrameBuffer`/`GXDestroyCopyTex`/`GXDestroyTexObj`:
  offscreen/copy-texture bookkeeping the shim owns.

## Recko coverage (local tree)

- `crates/recko/src/flipper/gx` (~6.5k lines): full FIFO drain
  (CP/XF/BP opcodes, LOAD_INDX, CALL_DL), vertex decode (incl. JIT
  behind feature flag), TEV state + konst/indirect, texture decode
  (1.3k lines), EFB/XFB composition and copy handling.
- `crates/backend-wgpu` (~8k lines): `RenderSink` impls
  (`ThreadedSink`, `InlineSink`), WESL uber-shader with per-draw
  specialization constants, pipeline + shader caches on disk.
- `InlineSink::new(device, queue, format)` takes an external wgpu
  device/queue — Repose can own both. `GxRenderer::efb_view()` exposes
  the finished EFB texture for sampling: present = Repose draws that
  texture. No surface ownership, no readback.
- `RamView` already borrows MEM1/MEM2 slices by physical address with
  per-page generations — texture-change detection keys off that.
- `crates/web` is a working wasm build (default-features=false kills
  the Cranelift JITs). TP renders in Recko: `images/twilight.png`.
- Caveat from Recko's own README: most games have some visual
  glitches. Aurora remains the accuracy oracle; expect a parity-fix
  tail, measured frame-by-frame.

## Gaps to build

1. **GX API shim** (the new Rust code): implement the 158 functions as
   FIFO/register writes into `GraphicsProcessor` (reuse Aurora's
   `lib/dolphin/gx` packing as the byte-layout reference), plus shim-
   owned `GXTexObj`/`GXTlutObj` mirrors for the `GXGetTexObj*`
   queries and CPU-side texture uploads (`GXLoadTexObj` copies texel
   data from game memory; TLUT likewise).
2. **Memory adaptation**: `GraphicsProcessor::drain_fifo` takes
   `&mut Mmio<GC>` which owns `Vec<u8>` RAM. The core's MEM1/MEM2 are
   C++ arenas with stable addresses — fork the gx crate and rebase
   `Mmio` reads/writes on borrowed `RamView` slices + shim-owned EFB
   buffers, or the shim copies buffers lazily per texture upload
   (hash-detected, like the emulator) and only borrows for vertex
   fetches. Vertex data is the hot path; decide by measuring.
3. **EFB/XFB semantics**: `GXCopyTex` → sink copy actions;
   `GXPeekZ` → `peek_efb_depth` (exists); XFB present pacing becomes
   "when Repose records", not VI-driven.
4. **wgpu 29 → 30**: backend-wgpu pins wgpu 29, Repose 0.38 uses 30.
   The fork bumps and absorbs API breakage in ~8k lines.
5. **Cache sharing**: `save_shader_cache`/`save_pipeline_cache`
   exist; decide whether Repose keeps its own or shares the directory.

## Phasing

- P0: done in the fork (see Status). Remaining trim: feature-gate or
  drop emulator-only crates (PPC JIT, DVD, DSP, debugger) from the
  default build so recko consumers pull only gx/host/mmio/backend.
- P1: done — shim + processor + Android verification (above).
- P2: parity harness — same core build, both GX backends behind a
  switch, screenshot diff per scene (launcher, intro, field, pause).
  Remaining known defects to burn down here: sky/character texture
  bind races and the sky/horse shading defects above. Line/point
  expansion is done; the JIT vertex path is out (scalar only).
- P3: full TP sweep; fix divergences (Aurora's `texture_convert.cpp`
  and bluewake's aurora patch set are the reference bug lists).
- P4: wasm — Repose web runner + repame audio/input on web; the
  `crates/web` build is the existence proof, not the template.

## Open questions

- Recko crate layout: `recko`/`backend-wgpu` crate names kept; shim crate
  name TBD at P1.
- Does P2's harness live in dusklight-re (CMake vs RustGX behind
  `cfg`) or as a standalone Rust binary driving the C++ core?
- EFB scale on mobile: Recko supports 1–4×; Aurora parity wants
  internal resolution from game settings plumbed through.
