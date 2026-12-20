//! Parser for the line-based bbforge DSL (.bbf). See `spec.rs` for the language.

use crate::anim::eval;
use crate::color::{parse_color, Palette, Rgba};
use crate::math::{v3, V3};
use crate::model::*;
use anyhow::{anyhow, bail, Result};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

pub fn parse(src: &str) -> Result<Model> {
    let mut p = Parser::default();
    for (i, raw) in src.lines().enumerate() {
        let line = raw.replace('\t', "    ");
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = (line.len() - trimmed.len()) as i32;
        let toks = tokenize(trimmed).map_err(|e| anyhow!("line {}: {e}", i + 1))?;
        if toks.is_empty() {
            continue;
        }
        p.line(indent, &toks).map_err(|e| anyhow!("line {}: {e:#}", i + 1))?;
    }
    p.finish()
}

/// Whitespace split; `"quoted"` tokens keep a leading `"` marker; `//` starts a comment.
fn tokenize(s: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if in_q {
            if c == '"' {
                in_q = false;
                out.push(std::mem::take(&mut cur));
            } else {
                cur.push(c);
            }
            continue;
        }
        match c {
            '"' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push('"');
                in_q = true;
            }
            '/' if chars.peek() == Some(&'/') => break,
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if in_q {
        bail!("unclosed quote");
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

pub(crate) fn num(s: &str) -> Result<f32> {
    s.parse::<f32>().map_err(|_| anyhow!("expected number, got '{s}'"))
}

pub(crate) fn vec3(s: &str) -> Result<V3> {
    let p: Vec<&str> = s.split(',').collect();
    if p.len() != 3 {
        bail!("expected x,y,z, got '{s}'");
    }
    Ok(v3(num(p[0])?, num(p[1])?, num(p[2])?))
}

fn size3(s: &str) -> Result<V3> {
    let p: Vec<&str> = s.split('x').collect();
    if p.len() != 3 {
        bail!("expected size WxHxD, got '{s}'");
    }
    let v = v3(num(p[0])?, num(p[1])?, num(p[2])?);
    if v.x < 0.0 || v.y < 0.0 || v.z < 0.0 {
        bail!("negative size '{s}'");
    }
    Ok(v)
}

fn wh(s: &str) -> Result<(u32, u32)> {
    let (a, b) = s.split_once('x').ok_or_else(|| anyhow!("expected WxH, got '{s}'"))?;
    let w: u32 = a.parse().map_err(|_| anyhow!("bad width in '{s}'"))?;
    let h: u32 = b.parse().map_err(|_| anyhow!("bad height in '{s}'"))?;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        bail!("texture size must be 1..4096, got '{s}'");
    }
    Ok((w, h))
}

fn ints(s: &str, n: usize) -> Result<Vec<i32>> {
    let v: Vec<i32> = s
        .split(',')
        .map(|p| p.parse::<i32>().map_err(|_| anyhow!("expected integers, got '{s}'")))
        .collect::<Result<_>>()?;
    if v.len() != n {
        bail!("expected {n} comma-separated integers, got '{s}'");
    }
    Ok(v)
}

fn split_kv(tok: &str) -> (&str, Option<&str>) {
    match tok.split_once('=') {
        Some((k, v)) => (k, Some(v)),
        None => (tok, None),
    }
}

fn next_val<'a>(t: &'a [String], i: &mut usize, inline: Option<&'a str>, key: &str) -> Result<&'a str> {
    if let Some(v) = inline {
        return Ok(v);
    }
    *i += 1;
    t.get(*i).map(|s| s.as_str()).ok_or_else(|| anyhow!("missing value after '{key}'"))
}

struct CurveB {
    bone: String,
    ch: Channel,
    axis: Option<usize>,
    keys: Vec<(f32, V3)>,
    interp: Interp,
}

struct AnimB {
    indent: i32,
    name: String,
    length: f32,
    mode: LoopMode,
    curves: Vec<CurveB>,
}

#[derive(Default)]
struct Parser {
    m: Model,
    stack: Vec<(i32, usize)>,
    anim: Option<AnimB>,
    done: Vec<AnimB>,
    pal: Palette,
}

impl Parser {
    fn line(&mut self, indent: i32, t: &[String]) -> Result<()> {
        if let Some(a) = &self.anim {
            if indent > a.indent {
                return self.track(t);
            }
            if let Some(a) = self.anim.take() {
                self.done.push(a);
            }
        }
        match t[0].as_str() {
            "model" => self.model_cmd(t),
            "pal" => self.pal_cmd(t),
            "bone" | "group" => self.bone_cmd(indent, t),
            "box" | "cube" => self.box_cmd(indent, t),
            "face" => self.face_cmd(t),
            "anim" => self.anim_cmd(indent, t),
            other => bail!("unknown command '{other}' (expected model|pal|bone|box|face|anim)"),
        }
    }

    fn model_cmd(&mut self, t: &[String]) -> Result<()> {
        self.m.name = t.get(1).ok_or_else(|| anyhow!("model: missing name"))?.clone();
        let mut i = 2;
        while i < t.len() {
            let (k, v) = split_kv(&t[i]);
            let val = next_val(t, &mut i, v, k)?;
            match k {
                "tex" => (self.m.tex_w, self.m.tex_h) = wh(val)?,
                "ppu" => {
                    self.m.ppu = num(val)?;
                    if !(0.25..=16.0).contains(&self.m.ppu) {
                        bail!("ppu must be 0.25..16");
                    }
                }
                "seed" => self.m.seed = val.parse().map_err(|_| anyhow!("bad seed '{val}'"))?,
                "noise" => self.m.noise = num(val)?.clamp(0.0, 1.0),
                "edge" => self.m.edge = num(val)?.clamp(0.0, 1.0),
                _ => bail!("model: unknown option '{k}' (tex ppu seed noise edge)"),
            }
            i += 1;
        }
        Ok(())
    }

    fn pal_cmd(&mut self, t: &[String]) -> Result<()> {
        for tok in &t[1..] {
            let (k, v) = tok.split_once('=').ok_or_else(|| anyhow!("pal: expected c=#hex, got '{tok}'"))?;
            let mut ch = k.chars();
            let c = match (ch.next(), ch.next()) {
                (Some(c), None) if !".-_ ".contains(c) => c,
                _ => bail!("pal: key must be one char (not . _), got '{k}'"),
            };
            let col = parse_color(v, &self.pal)?;
            self.pal.insert(c, col);
        }
        Ok(())
    }

    fn pop_to(&mut self, indent: i32) {
        while matches!(self.stack.last(), Some(&(ind, _)) if ind >= indent) {
            self.stack.pop();
        }
    }

    fn bone_cmd(&mut self, indent: i32, t: &[String]) -> Result<()> {
        let name = t.get(1).ok_or_else(|| anyhow!("bone: missing name"))?.clone();
        if self.m.bone_by_name(&name).is_some() {
            bail!("duplicate bone '{name}'");
        }
        self.pop_to(indent);
        let parent = self.stack.last().map(|&(_, b)| b);
        let origin = parent.map(|p| self.m.bones[p].origin).unwrap_or(V3::ZERO);
        let mut b = Bone { name, origin, rotation: V3::ZERO, parent, mirror: false };
        let mut i = 2;
        while i < t.len() {
            let (k, v) = split_kv(&t[i]);
            if let Some(rest) = k.strip_prefix('@') {
                b.origin = vec3(rest)?;
            } else {
                match k {
                    "r" => b.rotation = vec3(next_val(t, &mut i, v, k)?)?,
                    "mirror" => b.mirror = true,
                    _ => bail!("bone: unknown option '{k}' (@pivot, r, mirror)"),
                }
            }
            i += 1;
        }
        self.m.bones.push(b);
        self.stack.push((indent, self.m.bones.len() - 1));
        Ok(())
    }

    fn root_bone(&mut self) -> usize {
        if let Some(b) = self.m.bone_by_name("root") {
            return b;
        }
        self.m.bones.push(Bone {
            name: "root".into(),
            origin: V3::ZERO,
            rotation: V3::ZERO,
            parent: None,
            mirror: false,
        });
        self.m.bones.len() - 1
    }

    fn auto_cube_name(&self, base: &str) -> String {
        if self.m.cube_by_name(base).is_none() {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base}{n}"))
            .find(|s| self.m.cube_by_name(s).is_none())
            .unwrap_or_else(|| base.to_string())
    }

    fn box_cmd(&mut self, indent: i32, t: &[String]) -> Result<()> {
        self.pop_to(indent);
        let bone = match self.stack.last() {
            Some(&(_, b)) => b,
            None => self.root_bone(),
        };
        let mut i = 1;
        let mut name = None;
        if i < t.len() && vec3(&t[i]).is_err() {
            name = Some(t[i].clone());
            i += 1;
        }
        let from = vec3(t.get(i).ok_or_else(|| anyhow!("box: missing position x,y,z"))?)?;
        let size = size3(t.get(i + 1).ok_or_else(|| anyhow!("box: missing size WxHxD"))?)?;
        i += 2;
        let name = match name {
            Some(n) if self.m.cube_by_name(&n).is_some() => bail!("duplicate box name '{n}'"),
            Some(n) => n,
            None => self.auto_cube_name(&self.m.bones[bone].name.clone()),
        };
        let origin = self.m.bones[bone].origin;
        let mut c = Cube::new(name, from, from + size, origin, Some(bone));
        while i < t.len() {
            let (k, v) = split_kv(&t[i]);
            if let Some(rest) = k.strip_prefix('@') {
                c.origin = vec3(rest)?;
            } else if let (Some(fs), Some(val)) = (FaceDir::parse_group(k), v) {
                for f in fs {
                    if val == "none" || val == "off" {
                        c.faces[f.idx()].enabled = false;
                    } else {
                        c.faces[f.idx()].color = parse_color(val, &self.pal)?;
                    }
                }
            } else {
                match k {
                    "r" => c.rotation = vec3(next_val(t, &mut i, v, k)?)?,
                    "inf" => c.inflate = num(next_val(t, &mut i, v, k)?)?,
                    "c" => {
                        let col = parse_color(next_val(t, &mut i, v, k)?, &self.pal)?;
                        c.faces.iter_mut().for_each(|f| f.color = col);
                    }
                    "mat" => {
                        let mv = next_val(t, &mut i, v, k)?;
                        c.mat = Material::parse(mv)
                            .ok_or_else(|| anyhow!("unknown mat '{mv}' ({MATERIAL_NAMES})"))?;
                    }
                    "mx" => c.mirror = true,
                    _ => bail!("box: unknown option '{k}' (@pivot r inf c mat mx FACE=COLOR)"),
                }
            }
            i += 1;
        }
        self.m.cubes.push(c);
        Ok(())
    }

    fn face_cmd(&mut self, t: &[String]) -> Result<()> {
        let target = t.get(1).ok_or_else(|| anyhow!("face: missing BOX.FACE"))?;
        let (bn, fs) = target
            .rsplit_once('.')
            .ok_or_else(|| anyhow!("face: expected BOX.FACE (e.g. head.n), got '{target}'"))?;
        let ci = self.m.cube_by_name(bn).ok_or_else(|| anyhow!("face: unknown box '{bn}'"))?;
        let faces = FaceDir::parse_group(fs).ok_or_else(|| anyhow!("face: bad face '{fs}'"))?;
        let op = t.get(2).map(|s| s.as_str()).unwrap_or("");
        let apply = |m: &mut Model, f: &dyn Fn(&mut Face)| {
            for d in &faces {
                f(&mut m.cubes[ci].faces[d.idx()]);
            }
        };
        match op {
            "px" => {
                let mut i = 3;
                let mut off = (0, 0);
                if let Some(tok) = t.get(i).filter(|s| !s.starts_with('"')) {
                    let v = ints(tok, 2)?;
                    off = (v[0], v[1]);
                    i += 1;
                }
                let s = t
                    .get(i)
                    .and_then(|s| s.strip_prefix('"'))
                    .ok_or_else(|| anyhow!("px: expected \"row/row/...\""))?;
                let rows = self.px_rows(s)?;
                let op = PaintOp::Px { x: off.0, y: off.1, rows };
                apply(&mut self.m, &|f| f.ops.push(op.clone()));
            }
            "rect" => {
                let v = ints(t.get(3).ok_or_else(|| anyhow!("rect: missing x,y,w,h"))?, 4)?;
                let c = parse_color(t.get(4).ok_or_else(|| anyhow!("rect: missing color"))?, &self.pal)?;
                let op = PaintOp::Rect { x: v[0], y: v[1], w: v[2], h: v[3], c };
                apply(&mut self.m, &|f| f.ops.push(op.clone()));
            }
            "c" => {
                let c = parse_color(t.get(3).ok_or_else(|| anyhow!("c: missing color"))?, &self.pal)?;
                apply(&mut self.m, &|f| f.color = c);
            }
            "mat" => {
                let mv = t.get(3).ok_or_else(|| anyhow!("mat: missing name"))?;
                let mat = Material::parse(mv).ok_or_else(|| anyhow!("unknown mat '{mv}' ({MATERIAL_NAMES})"))?;
                apply(&mut self.m, &|f| f.mat = Some(mat));
            }
            "none" | "off" => apply(&mut self.m, &|f| f.enabled = false),
            _ => bail!("face: unknown op '{op}' (px rect c mat none)"),
        }
        Ok(())
    }

    fn px_rows(&self, s: &str) -> Result<Vec<Vec<Option<Rgba>>>> {
        s.split('/')
            .map(|row| {
                row.trim()
                    .chars()
                    .map(|ch| match ch {
                        '.' | ' ' => Ok(None),
                        '_' => Ok(Some([0, 0, 0, 0])),
                        c => self
                            .pal
                            .get(&c)
                            .copied()
                            .map(Some)
                            .ok_or_else(|| anyhow!("px: char '{c}' not in pal")),
                    })
                    .collect()
            })
            .collect()
    }

    fn anim_cmd(&mut self, indent: i32, t: &[String]) -> Result<()> {
        let name = t.get(1).ok_or_else(|| anyhow!("anim: missing name"))?.clone();
        let len_s = t.get(2).ok_or_else(|| anyhow!("anim: missing length (e.g. 1s)"))?;
        let length = num(len_s.trim_end_matches('s'))?;
        if length <= 0.0 {
            bail!("anim length must be > 0");
        }
        let mode = match t.get(3).map(|s| s.as_str()) {
            None | Some("loop") => LoopMode::Loop,
            Some("once") => LoopMode::Once,
            Some("hold") => LoopMode::Hold,
            Some(o) => bail!("anim: unknown mode '{o}' (loop once hold)"),
        };
        if self.done.iter().any(|a| a.name == name) {
            bail!("duplicate anim '{name}'");
        }
        self.anim = Some(AnimB { indent, name, length, mode, curves: Vec::new() });
        Ok(())
    }

    fn track(&mut self, t: &[String]) -> Result<()> {
        let a = self.anim.as_mut().ok_or_else(|| anyhow!("track outside anim"))?;
        let len = a.length;
        let bone = t[0].clone();
        let (ch, axis) = parse_channel(t.get(1).ok_or_else(|| anyhow!("track: missing channel"))?)?;
        let mut keys = Vec::new();
        let mut interp = Interp::Linear;
        let mut wave: Option<V3> = None;
        let (mut phase, mut cycles) = (0.0f32, 1.0f32);
        let mut off = if ch == Channel::Scale { V3::ONE } else { V3::ZERO };
        let mut i = 2;
        while i < t.len() {
            let tok = t[i].as_str();
            match tok {
                "linear" => interp = Interp::Linear,
                "smooth" | "catmullrom" => interp = Interp::Smooth,
                "step" => interp = Interp::Step,
                "wave" => wave = Some(key_val(next_val(t, &mut i, None, tok)?, axis)?),
                "phase" => phase = num(next_val(t, &mut i, None, tok)?)?,
                "cycles" => cycles = num(next_val(t, &mut i, None, tok)?)?.max(0.01),
                "off" => off = key_val(next_val(t, &mut i, None, tok)?, axis)?,
                _ => {
                    let (ts, vs) = tok
                        .split_once(':')
                        .ok_or_else(|| anyhow!("track: expected t:value, got '{tok}'"))?;
                    keys.push((time(ts, len)?, key_val(vs, axis)?));
                }
            }
            i += 1;
        }
        if let Some(amp) = wave {
            let steps = (8.0 * cycles).round().max(4.0) as usize;
            keys = (0..=steps)
                .map(|k| {
                    let f = k as f32 / steps as f32;
                    let s = (TAU * (cycles * f + phase)).sin();
                    (f * len, off + amp * s)
                })
                .collect();
            interp = Interp::Smooth;
        }
        if keys.is_empty() {
            bail!("track '{bone}': no keyframes (use t:v pairs or wave)");
        }
        keys.sort_by(|x, y| x.0.total_cmp(&y.0));
        a.curves.push(CurveB { bone, ch, axis, keys, interp });
        Ok(())
    }

    fn finish(mut self) -> Result<Model> {
        if let Some(a) = self.anim.take() {
            self.done.push(a);
        }
        self.m.expand_cube_mirrors();
        self.m.expand_bone_mirrors();
        let anims: Vec<Anim> = std::mem::take(&mut self.done)
            .into_iter()
            .map(|a| build_anim(&self.m, a))
            .collect::<Result<_>>()?;
        self.m.anims = anims;
        Ok(self.m)
    }
}

fn parse_channel(s: &str) -> Result<(Channel, Option<usize>)> {
    let full = match s {
        "rot" | "rotation" => Some(Channel::Rot),
        "pos" | "position" => Some(Channel::Pos),
        "scale" => Some(Channel::Scale),
        _ => None,
    };
    if let Some(c) = full {
        return Ok((c, None));
    }
    let b = s.as_bytes();
    if b.len() == 2 {
        let ch = match b[0] {
            b'r' => Some(Channel::Rot),
            b'p' => Some(Channel::Pos),
            b's' => Some(Channel::Scale),
            _ => None,
        };
        let ax = match b[1] {
            b'x' => Some(0),
            b'y' => Some(1),
            b'z' => Some(2),
            _ => None,
        };
        if let (Some(c), Some(a)) = (ch, ax) {
            return Ok((c, Some(a)));
        }
    }
    bail!("bad channel '{s}' (rot pos scale rx ry rz px py pz sx sy sz)")
}

fn key_val(s: &str, axis: Option<usize>) -> Result<V3> {
    if s.contains(',') {
        if axis.is_some() {
            bail!("single-axis channel takes one number, got '{s}'");
        }
        vec3(s)
    } else {
        let n = num(s)?;
        Ok(v3(n, n, n))
    }
}

fn time(s: &str, len: f32) -> Result<f32> {
    let t = if let Some(p) = s.strip_suffix('%') {
        num(p)? / 100.0 * len
    } else {
        num(s.trim_end_matches('s'))?
    };
    if t < 0.0 {
        bail!("negative time '{s}'");
    }
    Ok(t)
}

type Slot = [Option<(Vec<Key>, Interp)>; 3];

fn build_anim(m: &Model, a: AnimB) -> Result<Anim> {
    let mut groups: BTreeMap<(usize, Channel), Slot> = BTreeMap::new();
    for c in a.curves {
        let b = m
            .bone_by_name(&c.bone)
            .ok_or_else(|| anyhow!("anim '{}': unknown bone '{}'", a.name, c.bone))?;
        let slot = groups.entry((b, c.ch)).or_insert_with(|| [None, None, None]);
        let axes: Vec<usize> = match c.axis {
            Some(x) => vec![x],
            None => vec![0, 1, 2],
        };
        for ax in axes {
            let keys: Vec<Key> = c
                .keys
                .iter()
                .map(|(t, v)| Key { t: *t, v: v3(v.get(ax), 0.0, 0.0), interp: c.interp })
                .collect();
            if let Some((k, _)) = slot[ax].as_mut() {
                k.extend(keys);
                k.sort_by(|x, y| x.t.total_cmp(&y.t));
            } else {
                slot[ax] = Some((keys, c.interp));
            }
        }
    }
    let mut tracks = Vec::new();
    for ((bone, ch), slot) in groups {
        let mut times: Vec<f32> = slot.iter().flatten().flat_map(|(k, _)| k.iter().map(|k| k.t)).collect();
        times.sort_by(|x, y| x.total_cmp(y));
        times.dedup_by(|x, y| (*x - *y).abs() < 1e-4);
        let def = if ch == Channel::Scale { 1.0 } else { 0.0 };
        let interp = slot.iter().flatten().next().map(|(_, i)| *i).unwrap_or(Interp::Linear);
        let keys = times
            .iter()
            .map(|&t| {
                let mut v = V3::ZERO;
                for (ax, s) in slot.iter().enumerate() {
                    let val = match s {
                        Some((k, _)) => eval(k, t, v3(def, 0.0, 0.0)).x,
                        None => def,
                    };
                    v.set(ax, val);
                }
                Key { t, v, interp }
            })
            .collect();
        tracks.push(Track { bone, ch, keys });
    }
    Ok(Anim { name: a.name, length: a.length, mode: a.mode, tracks })
}
