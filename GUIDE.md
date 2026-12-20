# bbforge: installation and usage

bbforge is an engine that lets an AI build 3D models for Blockbench, with textures, animations and renders.

## 1. Install (2 minutes)

1. Open [Releases](https://github.com/godes2020/bbforge/releases) and download `bbforge-v0.1.0-windows-x64.zip`.
2. Unzip it anywhere, for example to your Desktop.
3. Done. Nothing to install: `bbforge.exe` is a single standalone file.

You need [Blockbench](https://www.blockbench.net/) to open the finished models. MP4 output needs `ffmpeg` in PATH; PNG and GIF work without it.

What is in the archive:

| File | Purpose |
|---|---|
| `bin\bbforge.exe` | the engine |
| `make.bat` | build a model in one click |
| `PROMPT_CHATGPT.md` | prompt for ChatGPT |
| `AGENTS.md` | instructions for Codex / Claude Code / Cursor |
| `GUIDE.md` | this guide |
| `models\` | put your `.bbf` scripts here |
| `out\` | finished models and renders land here |
| `examples\` | examples: a fox and a chest |

## 2. Quick check

Drag `models\fox.bbf` onto `make.bat`.

The `out\` folder will contain:
- `fox.bbmodel`: open it in Blockbench (File → Open Model);
- `fox.png`: a preview from 4 sides;
- `fox_spin.gif`: the model spinning.

With an animation, from a terminal in the bbforge folder:

```powershell
.\make.bat models\fox.bbf walk
```

This also creates `out\fox_walk.gif`.

## 3. Working with ChatGPT

1. Open `PROMPT_CHATGPT.md`, copy everything below the line and send it to ChatGPT as your first message.
2. ChatGPT replies "Ready. What should I model?".
3. Ask for what you need: "make a green dragon with a flying animation called fly".
4. Save the code from the reply as `models\dragon.bbf`. Use UTF-8 and the `.bbf` extension, not `.txt`.
5. Drag the file onto `make.bat`, or with the animation: `.\make.bat models\dragon.bbf fly`.
6. Got an error? Paste its text to ChatGPT. It includes the line number, so ChatGPT can fix it.
7. Don't like the look? Send ChatGPT the picture `out\dragon.png` and say what to change.

## 4. Working with AI agents (they run the engine themselves)

**Codex / Cursor / Claude Code:** open the bbforge folder in the agent. It reads `AGENTS.md` and works on its own: writes the script, builds it, checks the preview and fixes it.

**MCP** (the agent calls the engine directly and sees the preview as an image):

Claude Code:
```powershell
claude mcp add bbforge -- "C:\path\to\bbforge\bin\bbforge.exe" mcp
```

Codex, file `%USERPROFILE%\.codex\config.toml`:
```toml
[mcp_servers.bbforge]
command = "C:\\path\\to\\bbforge\\bin\\bbforge.exe"
args = ["mcp"]
```

MCP tools: `bb_spec` (reference), `bb_build` (build + preview), `bb_render` (png/gif/mp4), `bb_inspect` (structure).

## 5. Manual commands

```powershell
bin\bbforge.exe spec                                   # language reference
bin\bbforge.exe build models\fox.bbf -o out\fox.bbmodel --png out\fox.png
bin\bbforge.exe render models\fox.bbf -o out\walk.gif --anim walk --size 400
bin\bbforge.exe render models\fox.bbf -o out\spin.gif --turntable 48
bin\bbforge.exe render models\fox.bbf -o out\pose.png --anim walk --at 0.2 --view iso
bin\bbforge.exe render out\any.bbmodel -o out\look.png --view quad   # render any .bbmodel
bin\bbforge.exe inspect models\fox.bbf                 # bone tree and bounds
```

Camera views: `front back left right top bottom iso iso2 quad`, or angles `yaw,pitch`, for example `--view 30,20`.
Size: `--size 512` or `--size 800x600`. Background: `--bg #ffffff`; transparent PNG: `--bg none`.

## 6. The language in one minute

```
model chick tex 32x32                 # name and texture size
pal y=#ffd84a o=#ff8c1a k=#1d1a18     # palette: $y, $o, $k
bone body @0,4,0                      # bone with its pivot point
  box body -3,1,-3 6x5x6 c $y mat fur # cube: corner x,y,z, size WxHxD, color, material
  box beak -1,3,-5 2x1x2 c $o
  face body.n px 1,1 "k....k"         # pixel-art eyes on the front face
  bone leg_l @-1.5,1,0 mirror         # mirror = the other leg is created automatically
    box -2,0,-1 1x1x1 c $o
anim walk 0.6s                        # animation, loops by default
  leg_l rx wave 25                    # swing the leg
  leg_r rx wave 25 phase 0.5
  body pz 0:0 50%:-0.3 100%:0 smooth  # keys: time:value
```

- 16 units = 1 block. Y is up. The model faces north (−Z).
- Materials: `plain skin wood bark stone brick metal fur cloth grass leaves glass scales`.
- Full reference: `bin\bbforge.exe spec`.

## 7. Troubleshooting

| Problem | Fix |
|---|---|
| `make.bat` flashes and closes | Run it from a terminal to see the error: `.\make.bat models\x.bbf` |
| `line N: ...` | Error on line N of the script. Give the text to the AI |
| `warning: ... floating` | A cube floats in the air and touches nothing |
| `texture grew ...` | The texture did not fit and grew automatically. Not an error |
| Windows SmartScreen blocks the exe | "More info" → "Run anyway". The file is not signed, which is normal for open source |
| MP4 is not created | Install ffmpeg, or use `.gif` |

## 8. Build from source (developers)

You need [Rust](https://rustup.rs/).

```powershell
git clone https://github.com/godes2020/bbforge
cd bbforge
cargo build --release
cargo test --release
```

The binary is `target\release\bbforge.exe`. If the folder path is very long and the build fails with `os error 2`, set a short `$env:CARGO_TARGET_DIR = "C:\bbt"`.
