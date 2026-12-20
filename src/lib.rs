//! bbforge: headless Blockbench-compatible modeler for AI agents.
//! DSL -> model -> auto-UV texture -> .bbmodel export + CPU renders.

pub mod anim;
pub mod bbmodel;
pub mod color;
pub mod dsl;
pub mod import;
pub mod lint;
pub mod math;
pub mod mcp;
pub mod model;
pub mod render;
pub mod rng;
pub mod spec;
pub mod texture;

use anyhow::{Context, Result};
use math::V3;
use model::Model;
use std::path::Path;

/// DSL source -> textured, linted model.
pub fn compile(src: &str) -> Result<Model> {
    let mut m = dsl::parse(src)?;
    texture::build(&mut m)?;
    let w = lint::lint(&m);
    m.warnings.extend(w);
    Ok(m)
}

/// Load `.bbmodel` (import) or `.bbf` (compile).
pub fn load_file(path: &Path) -> Result<Model> {
    let src = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let is_bb = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bbmodel"));
    if is_bb {
        import::from_bbmodel(&src)
    } else {
        compile(&src)
    }
}

pub fn save_bbmodel(m: &Model, path: &Path) -> Result<()> {
    let j = bbmodel::to_json(m)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string(&j)?).with_context(|| format!("write {}", path.display()))
}

pub fn fnum(x: f32) -> String {
    let v = (x * 1000.0).round() / 1000.0;
    if v == 0.0 {
        "0".into()
    } else {
        format!("{v}")
    }
}

pub fn fv(v: V3) -> String {
    format!("{},{},{}", fnum(v.x), fnum(v.y), fnum(v.z))
}

pub fn summary(m: &Model) -> String {
    let tex = m
        .textures
        .first()
        .map(|t| format!("{}x{}", t.img.width(), t.img.height()))
        .unwrap_or_else(|| "none".into());
    let anims = if m.anims.is_empty() {
        "-".to_string()
    } else {
        m.anims.iter().map(|a| format!("{}({}s)", a.name, fnum(a.length))).collect::<Vec<_>>().join(" ")
    };
    let mut s = format!("{}: {} bones, {} boxes, tex {}, anims {}", m.name, m.bones.len(), m.cubes.len(), tex, anims);
    for w in &m.warnings {
        s.push_str("\n! ");
        s.push_str(w);
    }
    s
}

/// Bone tree with pivots and rest-pose world bounds.
pub fn inspect(m: &Model) -> String {
    let bw = anim::bone_worlds(m, None);
    let mut out = summary(m);
    fn rec(m: &Model, bw: &[math::M4], b: usize, depth: usize, out: &mut String) {
        let bone = &m.bones[b];
        let cubes = m.bone_cubes(b);
        let pts: Vec<V3> = cubes.iter().flat_map(|&c| anim::cube_corners(m, bw, &m.cubes[c])).collect();
        let mut line = format!("\n{}{} @{}", "  ".repeat(depth), bone.name, fv(bone.origin));
        if bone.rotation != V3::ZERO {
            line.push_str(&format!(" r{}", fv(bone.rotation)));
        }
        if !pts.is_empty() {
            let (lo, hi) = anim::aabb(&pts);
            let names: Vec<&str> = cubes.iter().map(|&c| m.cubes[c].name.as_str()).collect();
            line.push_str(&format!(" [{} .. {}] {}", fv(lo), fv(hi), names.join(",")));
        }
        out.push_str(&line);
        for k in m.children(b) {
            rec(m, bw, k, depth + 1, out);
        }
    }
    for r in m.roots() {
        rec(m, &bw, r, 0, &mut out);
    }
    out
}
