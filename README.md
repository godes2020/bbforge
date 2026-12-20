# bbforge

**A headless "Blockbench for AI", written in Rust.** An AI writes a short text script; bbforge turns it into:

- a **Blockbench Generic Model** (`.bbmodel`) with an embedded texture (verified in Blockbench 5.2.4);
- **automatic UV mapping and procedural textures**: the AI never computes UVs or paints 64×64 pixels by hand;
- **Blockbench animations**: rotation/position/scale, linear/smooth (catmullrom)/step, loop/once/hold;
- **CPU renders**, no GPU needed: PNG, a 4-view sheet, turntables and animation playback as GIF/MP4/PNG frames.

Rotations and animation signs match Blockbench exactly (Euler ZYX, any angle). `tests/parity.rs` checks this against reference values captured from a live Blockbench.

![demo](docs/fox_quad.png)

![walk](docs/fox_walk.gif) ![spin](docs/fox_spin.gif)

**Download:** [Releases](https://github.com/godes2020/bbforge/releases) · **Install and usage guide:** [GUIDE.md](GUIDE.md)

## Why it saves AI tokens

| | Blockbench MCP (one cube per call) | bbforge |
|---|---|---|
| Fox with 4 legs, tail and 2 animations | dozens of tool calls, manual UVs | 1 call, ~30 lines |
| Symmetry | duplicate and edit | `mirror` / `mx` |
| Texture | paint pixels | `c`, `mat`, `pal` + small `px` details |
| Checking the result | screenshots one by one | 4-view preview returned by `build` |
| Errors | JS exceptions | `line 3: expected size WxHxD` |

## Quick start

```powershell
bin\bbforge.exe build examples\fox.bbf -o out\fox.bbmodel --png out\fox.png
bin\bbforge.exe render examples\fox.bbf -o out\walk.gif --anim walk
```

Or drag a `.bbf` file onto `make.bat`.

## Use it with AI

- **ChatGPT:** paste [PROMPT_CHATGPT.md](PROMPT_CHATGPT.md) as your first message.
- **Codex / Claude Code / Cursor:** open the folder; agents read [AGENTS.md](AGENTS.md).
- **MCP server (stdio):** `bbforge.exe mcp`. Tools: `bb_spec`, `bb_build` (returns a preview image), `bb_render`, `bb_inspect`.

```powershell
claude mcp add bbforge -- C:\path\to\bbforge.exe mcp
```

## The language at a glance

```
model fox tex 64x64
pal o=#e07a2e w=#f4efe6 k=#1d1a18
bone body @0,8,0
  box body -3,5,-5 6x5x10 c $o mat fur d=$w
  bone head @0,9,-5
    box head -3,6,-10 6x6x5 c $o mat fur
    face head.n px 0,2 "....../.k..k."
  bone fleg_l @-2,5,-3 mirror          # also creates fleg_r
    box -3,0,-4 2x5x2 c $k
anim walk 0.8s
  fleg_l rx wave 30
  fleg_r rx wave 30 phase 0.5
```

Full reference: `bbforge spec` ([src/spec.rs](src/spec.rs)). Materials: plain skin wood bark stone brick metal fur cloth grass leaves glass scales.

## Build from source

```powershell
cargo build --release
cargo test --release
```

The binary is `target/release/bbforge.exe`. On Windows, a very long project path can break the build (`build_script_build ... os error 2`, MAX_PATH). Set a short `CARGO_TARGET_DIR`, for example `C:\bbt`.

## Limitations (v0.1)

- Cubes only; Blockbench mesh elements are not supported.
- `.bbmodel` import is for rendering and `inspect`; there is no conversion back to the DSL yet.
- Animations are bone-only; no effects or particles.
- MP4 output needs `ffmpeg` in PATH.
