//! Auto UV atlas packing + procedural face painting.
//! The AI never writes UV numbers: every face gets its own pixel region,
//! mirrored cubes reuse their source region with flipped u.

use crate::color::shade;
use crate::model::*;
use crate::rng::{hash4, signed, unit, vnoise};
use anyhow::Result;
use image::RgbaImage;

struct Item {
    cube: usize,
    face: usize,
    w: u32,
    h: u32,
    x: u32,
    y: u32,
}

const MIN_TEX: u32 = 16;
const MAX_TEX: u32 = 4096;

fn face_px(ppu: f32, c: &Cube, f: FaceDir) -> Option<(u32, u32)> {
    let (fw, fh) = c.face_size(f);
    if fw <= 1e-4 || fh <= 1e-4 {
        return None;
    }
    Some(((fw * ppu).round().max(1.0) as u32, (fh * ppu).round().max(1.0) as u32))
}

pub fn build(m: &mut Model) -> Result<()> {
    let mut items = Vec::new();
    let ppu = m.ppu;
    for (ci, c) in m.cubes.iter_mut().enumerate() {
        if c.uv_src.is_some() {
            continue;
        }
        for f in ALL_FACES {
            if !c.faces[f.idx()].enabled {
                continue;
            }
            match face_px(ppu, c, f) {
                Some((w, h)) => items.push(Item { cube: ci, face: f.idx(), w, h, x: 0, y: 0 }),
                None => c.faces[f.idx()].enabled = false,
            }
        }
    }
    let fixed = (m.tex_w > 0).then_some((m.tex_w, m.tex_h));
    let (tw, th) = pack(&mut items, fixed)?;
    if let Some((fw, fh)) = fixed {
        if (tw, th) != (fw, fh) {
            m.warnings.push(format!("texture grew {fw}x{fh} -> {tw}x{th} (faces did not fit)"));
        }
    }
    let mut img = RgbaImage::new(tw, th);
    for it in &items {
        let c = &m.cubes[it.cube];
        let face = &c.faces[it.face];
        let mat = face.mat.unwrap_or(c.mat);
        let key = ((it.cube as u64) << 3) | it.face as u64;
        let seed = m.seed ^ key.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        paint(&mut img, it, face, mat, seed, m.noise, m.edge);
    }
    for it in &items {
        let f = &mut m.cubes[it.cube].faces[it.face];
        f.uv = [it.x as f32, it.y as f32, (it.x + it.w) as f32, (it.y + it.h) as f32];
        f.tex = 0;
    }
    for ci in 0..m.cubes.len() {
        let Some((src, flip)) = m.cubes[ci].uv_src else { continue };
        for f in ALL_FACES {
            let sf = if flip { f.mirror_x() } else { f };
            let (mut uv, en) = {
                let s = &m.cubes[src].faces[sf.idx()];
                (s.uv, s.enabled)
            };
            if flip {
                uv.swap(0, 2);
            }
            let d = &mut m.cubes[ci].faces[f.idx()];
            d.uv = uv;
            d.enabled = en;
            d.tex = 0;
        }
    }
    m.textures = vec![Texture { name: format!("{}.png", m.name), img, uv_w: tw as f32, uv_h: th as f32 }];
    Ok(())
}

fn np2(v: u32) -> u32 {
    v.max(1).next_power_of_two()
}

/// Shelf packing; returns used height.
fn shelf(items: &mut [Item], w: u32) -> u32 {
    let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
    for it in items.iter_mut() {
        if x + it.w > w {
            y += row;
            x = 0;
            row = 0;
        }
        it.x = x;
        it.y = y;
        x += it.w;
        row = row.max(it.h);
    }
    y + row
}

fn pack(items: &mut [Item], fixed: Option<(u32, u32)>) -> Result<(u32, u32)> {
    items.sort_by(|a, b| b.h.cmp(&a.h).then(b.w.cmp(&a.w)));
    let area: u64 = items.iter().map(|i| (i.w * i.h) as u64).sum();
    let maxw = items.iter().map(|i| i.w).max().unwrap_or(1);
    let mut w = match fixed {
        Some((fw, _)) => fw,
        None => np2(((area as f64 * 1.15).sqrt().ceil() as u32).max(maxw).max(MIN_TEX)),
    };
    loop {
        if w > MAX_TEX {
            anyhow::bail!("texture would exceed {MAX_TEX}px; lower ppu or box sizes");
        }
        let w_eff = w.max(np2(maxw));
        let used = shelf(items, w_eff);
        if let Some((fw, fh)) = fixed {
            if w_eff == fw && used <= fh {
                return Ok((fw, fh));
            }
            if w_eff == fw {
                w = fw * 2;
                continue;
            }
        }
        let min_h = fixed.map(|f| f.1).unwrap_or(MIN_TEX);
        let h = np2(used).max(min_h);
        if h > w_eff * 2 {
            w = w_eff * 2;
            continue;
        }
        return Ok((w_eff, h));
    }
}

fn paint(img: &mut RgbaImage, it: &Item, face: &Face, mat: Material, seed: u64, noise: f32, edge: f32) {
    let (w, h) = (it.w, it.h);
    for y in 0..h {
        for x in 0..w {
            let (k, a) = material_px(mat, x, y, w, h, seed);
            let n = if mat == Material::Glass { 0.0 } else { signed(hash4(seed, x as u64, y as u64, 7)) * noise };
            let mut c = shade(face.color, k + n);
            if edge > 0.0 && (x == 0 || y == 0 || x + 1 == w || y + 1 == h) {
                c = shade(c, 1.0 - edge);
            }
            if let Some(a) = a {
                c[3] = (c[3] as f32 * a).round() as u8;
            }
            img.put_pixel(it.x + x, it.y + y, image::Rgba(c));
        }
    }
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
            img.put_pixel(it.x + x as u32, it.y + y as u32, image::Rgba(c));
        }
    };
    for op in &face.ops {
        match op {
            PaintOp::Rect { x, y, w: rw, h: rh, c } => {
                for yy in *y..y + rh {
                    for xx in *x..x + rw {
                        put(xx, yy, *c);
                    }
                }
            }
            PaintOp::Px { x, y, rows } => {
                for (ry, row) in rows.iter().enumerate() {
                    for (rx, cell) in row.iter().enumerate() {
                        if let Some(c) = cell {
                            put(x + rx as i32, y + ry as i32, *c);
                        }
                    }
                }
            }
        }
    }
}

/// Brightness multiplier and optional alpha multiplier for a material pixel.
fn material_px(mat: Material, x: u32, y: u32, w: u32, h: u32, s: u64) -> (f32, Option<f32>) {
    let (xi, yi) = (x as u64, y as u64);
    let r = |a: u64, b: u64, c: u64| signed(hash4(s, a, b, c));
    let border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
    match mat {
        Material::Plain => (1.0, None),
        Material::Skin => (1.0 + 0.03 * r(xi, yi, 1), None),
        Material::Wood => {
            let row = (y / 4) as u64;
            if y % 4 == 3 {
                (0.72, None)
            } else {
                (1.0 + 0.06 * r(row, 0, 2) + 0.06 * r(xi / 2, row, 3), None)
            }
        }
        Material::Bark => {
            if unit(hash4(s, xi, yi / 3, 4)) < 0.12 {
                (0.7, None)
            } else {
                (1.0 + 0.12 * r(xi, yi / 2, 5), None)
            }
        }
        Material::Stone => (1.0 + 0.14 * vnoise(s, x as f32 / 3.0, y as f32 / 3.0) + 0.05 * r(xi, yi, 6), None),
        Material::Brick => {
            let row = y / 4;
            let off = if row % 2 == 1 { 4 } else { 0 };
            let col = (x + off) / 8;
            if y % 4 == 3 || (x + off) % 8 == 7 {
                (1.35, None)
            } else {
                (1.0 + 0.08 * r(col as u64, row as u64, 7), None)
            }
        }
        Material::Metal => {
            let t = if h > 1 { y as f32 / (h - 1) as f32 } else { 0.5 };
            let k = if y == 0 { 1.25 } else { 1.12 - 0.24 * t };
            (k + 0.03 * r(xi, yi, 8), None)
        }
        Material::Fur => (1.0 + 0.14 * r(xi, yi / 2, 9), None),
        Material::Cloth => (if (x + y).is_multiple_of(2) { 1.04 } else { 0.96 }, None),
        Material::Grass => {
            if unit(hash4(s, xi, yi, 10)) < 0.12 {
                (1.22, None)
            } else {
                (1.0 + 0.15 * r(xi, yi, 11), None)
            }
        }
        Material::Leaves => {
            let u = unit(hash4(s, xi, yi, 12));
            if u < 0.1 && !border {
                (1.0, Some(0.0))
            } else if u < 0.25 {
                (0.8, None)
            } else {
                (1.0 + 0.15 * r(xi, yi, 13), None)
            }
        }
        Material::Glass => {
            if border {
                (1.15, None)
            } else if (x + y).is_multiple_of(6) {
                (1.3, Some(0.55))
            } else {
                (1.0, Some(0.35))
            }
        }
        Material::Scales => {
            let row = y / 3;
            let off = if row % 2 == 1 { 2 } else { 0 };
            if y % 3 == 2 || (x + off).is_multiple_of(4) {
                (0.82, None)
            } else {
                (1.0 + 0.05 * r(xi, yi, 14), None)
            }
        }
    }
}
