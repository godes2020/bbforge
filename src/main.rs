use anyhow::{anyhow, bail, Result};
use bbforge::color::{parse_color, Palette};
use bbforge::render::{self, FrameOpts, DEFAULT_BG};
use std::io::Read;
use std::path::{Path, PathBuf};

const USAGE: &str = "bbforge — Blockbench models for AI (Rust)

  bbforge spec                                 DSL reference
  bbforge build IN.bbf|- [-o OUT.bbmodel] [--tex TEX.png] [--png OUT.png] [--view quad] [--size 512]
  bbforge render IN.bbf|IN.bbmodel -o OUT.(png|gif|mp4|folder)
         [--view iso|front|back|left|right|top|iso2|quad|yaw,pitch] [--size 512|WxH]
         [--turntable N] [--anim NAME] [--fps 20] [--spin] [--bg #hex|none] [--at SECONDS]
  bbforge inspect IN.bbf|IN.bbmodel
  bbforge mcp                                  MCP stdio server (tools: bb_spec bb_build bb_render bb_inspect)
";

struct Args {
    pos: Vec<String>,
    opts: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Args {
    fn parse(a: &[String], bools: &[&str]) -> Result<Args> {
        let mut r = Args { pos: vec![], opts: vec![], flags: vec![] };
        let mut i = 0;
        while i < a.len() {
            let s = &a[i];
            if s.starts_with('-') && s.len() > 1 {
                let key = if s == "-o" { "--out".to_string() } else { s.clone() };
                if bools.contains(&key.as_str()) {
                    r.flags.push(key);
                } else {
                    i += 1;
                    let v = a.get(i).ok_or_else(|| anyhow!("missing value for {s}"))?;
                    r.opts.push((key, v.clone()));
                }
            } else {
                r.pos.push(s.clone());
            }
            i += 1;
        }
        Ok(r)
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.opts.iter().rev().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn has(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f == k)
    }
    fn input(&self) -> Result<&str> {
        self.pos.first().map(|s| s.as_str()).ok_or_else(|| anyhow!("missing input file\n\n{USAGE}"))
    }
}

fn load(input: &str) -> Result<bbforge::model::Model> {
    if input == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        return bbforge::compile(&s);
    }
    bbforge::load_file(Path::new(input))
}

fn size_of(a: &Args) -> Result<(u32, u32)> {
    let s = a.get("--size").unwrap_or("512");
    let (w, h) = match s.split_once('x') {
        Some((w, h)) => (w.parse::<u32>()?, h.parse::<u32>()?),
        None => {
            let n = s.parse::<u32>().map_err(|_| anyhow!("bad --size '{s}'"))?;
            (n, n)
        }
    };
    if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) {
        bail!("--size must be 16..4096");
    }
    Ok((w, h))
}

fn bg_of(a: &Args) -> Result<Option<bbforge::color::Rgba>> {
    match a.get("--bg") {
        None => Ok(Some(DEFAULT_BG)),
        Some("none") => Ok(None),
        Some(s) => Ok(Some(parse_color(s, &Palette::new())?)),
    }
}

fn build(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[])?;
    let input = a.input()?;
    let m = load(input)?;
    let out = match a.get("--out") {
        Some(o) => PathBuf::from(o),
        None if input == "-" => PathBuf::from(format!("{}.bbmodel", m.name)),
        None => Path::new(input).with_extension("bbmodel"),
    };
    bbforge::save_bbmodel(&m, &out)?;
    println!("wrote {}", out.display());
    if let (Some(t), Some(tex)) = (a.get("--tex"), m.textures.first()) {
        tex.img.save(t)?;
        println!("wrote {t}");
    }
    if let Some(p) = a.get("--png") {
        let (w, h) = size_of(&a)?;
        render::render_still(&m, a.get("--view").unwrap_or("quad"), w, h, bg_of(&a)?, None)?.save(p)?;
        println!("wrote {p}");
    }
    println!("{}", bbforge::summary(&m));
    Ok(())
}

fn render_cmd(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["--spin"])?;
    let m = load(a.input()?)?;
    let out = PathBuf::from(a.get("--out").ok_or_else(|| anyhow!("render needs -o OUT"))?);
    let (w, h) = size_of(&a)?;
    let view = a.get("--view").unwrap_or("iso").to_string();
    let turntable = a.get("--turntable").map(|s| s.parse::<u32>()).transpose()?;
    let anim = a.get("--anim").map(String::from);
    let fps = a.get("--fps").map(|s| s.parse::<u32>()).transpose()?.unwrap_or(20);
    let bg = bg_of(&a)?;
    let at = a.get("--at").map(|s| s.parse::<f32>()).transpose()?;
    if turntable.is_none() && (anim.is_none() || at.is_some()) {
        let pose = anim.as_deref().zip(at);
        render::render_still(&m, &view, w, h, bg, pose)?.save(&out)?;
        println!("wrote {}", out.display());
        return Ok(());
    }
    let is_gif = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let opts = FrameOpts {
        view,
        w,
        h,
        bg: if is_gif { bg.or(Some(DEFAULT_BG)) } else { bg },
        fps,
        turntable,
        anim,
        spin: a.has("--spin"),
    };
    let frames = render::render_frames(&m, &opts)?;
    println!("{}", render::save_frames(frames, fps, &out)?);
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(|s| s.as_str()).unwrap_or("help") {
        "spec" => print!("{}", bbforge::spec::SPEC),
        "build" => build(rest)?,
        "render" => render_cmd(rest)?,
        "inspect" => {
            let a = Args::parse(rest, &[])?;
            println!("{}", bbforge::inspect(&load(a.input()?)?));
        }
        "mcp" => bbforge::mcp::serve()?,
        "help" | "-h" | "--help" => print!("{USAGE}"),
        other => bail!("unknown command '{other}'\n\n{USAGE}"),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}
