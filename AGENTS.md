# Instructions for AI agents (Codex, Claude Code, Cursor, etc.)

This project is bbforge, a "Blockbench for AI" engine. Models are written as `.bbf` text scripts.

## Workflow

1. Read the language reference: `bin\bbforge.exe spec`.
2. Write the script to `models\<name>.bbf`.
3. Build: `bin\bbforge.exe build models\<name>.bbf -o out\<name>.bbmodel --png out\<name>.png --view quad`.
4. Open `out\<name>.png` and look at the model. Fix the script and rebuild. Errors include the line number.
5. Render an animation: `bin\bbforge.exe render models\<name>.bbf -o out\<name>_walk.gif --anim walk`. Turntable: `--turntable 36`.
6. `out\<name>.bbmodel` opens in Blockbench as a Generic Model.

## Rules

- Do not edit `.bbmodel` by hand and do not compute UVs: the engine does that.
- Model one side; make the other with `mirror` (bone) or `mx` (cube).
- Set colors with `pal`, `c` and `mat`. Use `px` only for details.
- Put the pivot `@` at the joint. Cubes must touch each other.
- Show the model structure: `bin\bbforge.exe inspect models\<name>.bbf`.
- Examples: `examples\fox.bbf`, `examples\chest.bbf`.
- If the repo is built from source, the binary is `target\release\bbforge.exe` instead of `bin\bbforge.exe`.

## MCP (if the agent supports stdio MCP)

Server command: `bin\bbforge.exe mcp`. Tools: `bb_spec`, `bb_build`, `bb_render`, `bb_inspect`.

Codex (`%USERPROFILE%\.codex\config.toml`):

```toml
[mcp_servers.bbforge]
command = "C:\\path\\to\\bbforge\\bin\\bbforge.exe"
args = ["mcp"]
```

Claude Code: `claude mcp add bbforge -- "<path>\bin\bbforge.exe" mcp`
