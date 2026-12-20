//! MCP server over stdio (JSON-RPC 2.0, newline-delimited). 4 small tools.

use crate::color::{parse_color, Palette};
use crate::model::Model;
use crate::render::{self, FrameOpts, DEFAULT_BG};
use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const PROTOCOL: &str = "2025-06-18";

pub fn serve() -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(&line) {
            Ok(req) => handle(&req),
            Err(e) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}})),
        };
        if let Some(r) = resp {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn handle(req: &Value) -> Option<Value> {
    let id = req.get("id").filter(|v| !v.is_null())?.clone();
    let method = req["method"].as_str().unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "bbforge", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Blockbench cube models for AI. Call bb_spec once, then bb_build with a DSL script; look at the preview and iterate."
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => call(&req["params"]),
        _ => {
            return Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":format!("method not found: {method}")}}))
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn tools() -> Value {
    let src = json!({
        "script": {"type":"string","description":"DSL source"},
        "file": {"type":"string","description":"path to .bbf or .bbmodel instead of script"}
    });
    let mut build = src.clone();
    build["out"] = json!({"type":"string","description":"output .bbmodel path (default <name>.bbmodel)"});
    build["preview"] = json!({"type":"string","description":"quad|iso|iso2|front|back|left|right|top|yaw,pitch|none (default quad)"});
    build["size"] = json!({"type":"integer","description":"preview px (default 384)"});
    let mut rend = src.clone();
    rend["out"] = json!({"type":"string","description":".png still, or .gif/.mp4/folder for frames"});
    rend["view"] = json!({"type":"string","description":"as preview (default iso)"});
    rend["size"] = json!({"type":"integer","description":"px (default 512)"});
    rend["turntable"] = json!({"type":"integer","description":"frames for a 360 spin"});
    rend["anim"] = json!({"type":"string","description":"animation name to play"});
    rend["fps"] = json!({"type":"integer","description":"default 20"});
    rend["spin"] = json!({"type":"boolean","description":"spin camera while playing anim"});
    rend["bg"] = json!({"type":"string","description":"#hex or none (transparent png)"});
    rend["show"] = json!({"type":"boolean","description":"return still image inline"});
    json!([
        {"name":"bb_spec","description":"bbforge DSL reference. Read once before writing scripts.",
         "inputSchema":{"type":"object","properties":{}}},
        {"name":"bb_build","description":"Compile DSL to Blockbench .bbmodel (Generic Model, texture embedded). Returns stats, warnings, preview image.",
         "inputSchema":{"type":"object","properties":build}},
        {"name":"bb_render","description":"Render .bbf/.bbmodel/script: png still, or gif/mp4/png-folder turntable or animation.",
         "inputSchema":{"type":"object","properties":rend,"required":["out"]}},
        {"name":"bb_inspect","description":"Bone tree: pivots, rotations, rest bounds, box names, anims.",
         "inputSchema":{"type":"object","properties":src}}
    ])
}

fn call(p: &Value) -> Value {
    let name = p["name"].as_str().unwrap_or("");
    let args = &p["arguments"];
    match run_tool(name, args) {
        Ok(content) => json!({"content": content}),
        Err(e) => json!({"content":[{"type":"text","text":format!("error: {e:#}")}],"isError":true}),
    }
}

fn text(s: impl Into<String>) -> Value {
    json!({"type":"text","text":s.into()})
}

fn image(img: &image::RgbaImage) -> Result<Value> {
    let b = crate::bbmodel::png_bytes(img)?;
    Ok(json!({"type":"image","data":STANDARD.encode(b),"mimeType":"image/png"}))
}

fn load(args: &Value) -> Result<Model> {
    if let Some(s) = args["script"].as_str() {
        return crate::compile(s);
    }
    if let Some(f) = args["file"].as_str() {
        return crate::load_file(Path::new(f));
    }
    bail!("need 'script' or 'file'")
}

fn size(args: &Value, def: u32) -> u32 {
    args["size"].as_u64().map(|s| s.clamp(32, 2048) as u32).unwrap_or(def)
}

fn bg(args: &Value) -> Result<Option<crate::color::Rgba>> {
    match args["bg"].as_str() {
        None => Ok(Some(DEFAULT_BG)),
        Some("none") => Ok(None),
        Some(s) => Ok(Some(parse_color(s, &Palette::new())?)),
    }
}

fn run_tool(name: &str, args: &Value) -> Result<Vec<Value>> {
    match name {
        "bb_spec" => Ok(vec![text(crate::spec::SPEC)]),
        "bb_inspect" => Ok(vec![text(crate::inspect(&load(args)?))]),
        "bb_build" => {
            let m = load(args)?;
            let out = match args["out"].as_str() {
                Some(o) => PathBuf::from(o),
                None => PathBuf::from(format!("{}.bbmodel", m.name)),
            };
            crate::save_bbmodel(&m, &out)?;
            let mut content = vec![text(format!("wrote {}\n{}", out.display(), crate::summary(&m)))];
            let view = args["preview"].as_str().unwrap_or("quad");
            if view != "none" {
                let s = size(args, 384);
                content.push(image(&render::render_still(&m, view, s, s, Some(DEFAULT_BG), None)?)?);
            }
            Ok(content)
        }
        "bb_render" => {
            let m = load(args)?;
            let out = PathBuf::from(args["out"].as_str().ok_or_else(|| anyhow!("'out' is required"))?);
            let s = size(args, 512);
            let view = args["view"].as_str().unwrap_or("iso").to_string();
            let anim = args["anim"].as_str().map(String::from);
            let turntable = args["turntable"].as_u64().map(|n| n.clamp(1, 720) as u32);
            let bg = bg(args)?;
            if anim.is_none() && turntable.is_none() {
                let img = render::render_still(&m, &view, s, s, bg, None)?;
                img.save(&out)?;
                let mut c = vec![text(format!("wrote {}", out.display()))];
                if args["show"].as_bool().unwrap_or(false) {
                    c.push(image(&img)?);
                }
                return Ok(c);
            }
            let fps = args["fps"].as_u64().unwrap_or(20).clamp(1, 60) as u32;
            let opts = FrameOpts {
                view,
                w: s,
                h: s,
                // GIF/video have no real alpha: force a background.
                bg: if is_gif(&out) { bg.or(Some(DEFAULT_BG)) } else { bg },
                fps,
                turntable,
                anim,
                spin: args["spin"].as_bool().unwrap_or(false),
            };
            let frames = render::render_frames(&m, &opts)?;
            Ok(vec![text(render::save_frames(frames, fps, &out)?)])
        }
        _ => bail!("unknown tool '{name}'"),
    }
}

fn is_gif(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}
