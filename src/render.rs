//! CPU software rasterizer: perspective, z-buffer, nearest texels (Blockbench look),
//! cutout + translucent pass, 2x SSAA. Stills, quad sheets, turntables, animations.

use crate::anim::{bone_worlds, cube_local_box, cube_world, sample_time};
use crate::color::Rgba;
use crate::math::{v3, M4, V3};
use crate::model::*;
use anyhow::{anyhow, bail, Context, Result};
use image::RgbaImage;
use std::path::Path;

pub const DEFAULT_BG: Rgba = [0x2b, 0x2d, 0x33, 255];
const FOV_DEG: f32 = 30.0;
const SSAA: usize = 2;
const FILL: f32 = 0.88;

pub struct Tri {
    p: [V3; 3],
    uv: [[f32; 2]; 3],
    tex: usize,
    n: V3,
    rect: [f32; 4],
}

/// Face corners TL, TR, BR, BL — matching Blockbench uv orientation.
pub fn face_corners(lo: V3, hi: V3, f: FaceDir) -> [V3; 4] {
    let (x1, y1, z1, x2, y2, z2) = (lo.x, lo.y, lo.z, hi.x, hi.y, hi.z);
    match f {
        FaceDir::North => [v3(x2, y2, z1), v3(x1, y2, z1), v3(x1, y1, z1), v3(x2, y1, z1)],
        FaceDir::South => [v3(x1, y2, z2), v3(x2, y2, z2), v3(x2, y1, z2), v3(x1, y1, z2)],
        FaceDir::East => [v3(x2, y2, z2), v3(x2, y2, z1), v3(x2, y1, z1), v3(x2, y1, z2)],
        FaceDir::West => [v3(x1, y2, z1), v3(x1, y2, z2), v3(x1, y1, z2), v3(x1, y1, z1)],
        FaceDir::Up => [v3(x1, y2, z1), v3(x2, y2, z1), v3(x2, y2, z2), v3(x1, y2, z2)],
        FaceDir::Down => [v3(x1, y1, z2), v3(x2, y1, z2), v3(x2, y1, z1), v3(x1, y1, z1)],
    }
}

fn face_normal(f: FaceDir) -> V3 {
    match f {
        FaceDir::North => v3(0.0, 0.0, -1.0),
        FaceDir::South => v3(0.0, 0.0, 1.0),
        FaceDir::East => v3(1.0, 0.0, 0.0),
        FaceDir::West => v3(-1.0, 0.0, 0.0),
        FaceDir::Up => v3(0.0, 1.0, 0.0),
        FaceDir::Down => v3(0.0, -1.0, 0.0),
    }
}

pub fn build_tris(m: &Model, bw: &[M4]) -> Vec<Tri> {
    let mut out = Vec::new();
    for c in &m.cubes {
        let mw = cube_world(m, bw, c);
        let (lo, hi) = cube_local_box(c);
        for f in ALL_FACES {
            let fc = &c.faces[f.idx()];
            let Some(tex) = m.textures.get(fc.tex).filter(|_| fc.enabled) else { continue };
            let q = face_corners(lo, hi, f).map(|p| mw.point(p));
            let sx = tex.img.width() as f32 / tex.uv_w.max(1e-3);
            let sy = tex.img.height() as f32 / tex.uv_h.max(1e-3);
            let [u1, v1, u2, v2] = fc.uv;
            let base = [[u1 * sx, v1 * sy], [u2 * sx, v1 * sy], [u2 * sx, v2 * sy], [u1 * sx, v2 * sy]];
            let k = (fc.rot / 90) as usize % 4;
            let uvs: [[f32; 2]; 4] = std::array::from_fn(|i| base[(i + 4 - k) % 4]);
            let rect = [u1.min(u2) * sx, v1.min(v2) * sy, u1.max(u2) * sx, v1.max(v2) * sy];
            let n = mw.dir(face_normal(f)).norm();
            out.push(Tri { p: [q[0], q[1], q[2]], uv: [uvs[0], uvs[1], uvs[2]], tex: fc.tex, n, rect });
            out.push(Tri { p: [q[0], q[2], q[3]], uv: [uvs[0], uvs[2], uvs[3]], tex: fc.tex, n, rect });
        }
    }
    out
}

struct Cam {
    view: M4,
    eye: V3,
    tan: f32,
    aspect: f32,
    l1: V3,
    l2: V3,
}

impl Cam {
    fn new(eye: V3, target: V3, w: u32, h: u32) -> Cam {
        let fwd = (target - eye).norm();
        let up0 = if fwd.y < -0.98 {
            v3(0.0, 0.0, 1.0)
        } else if fwd.y > 0.98 {
            v3(0.0, 0.0, -1.0)
        } else {
            v3(0.0, 1.0, 0.0)
        };
        let right = fwd.cross(up0).norm();
        let up = right.cross(fwd);
        Cam {
            view: M4::look_at(eye, target, up),
            eye,
            tan: (FOV_DEG.to_radians() * 0.5).tan(),
            aspect: w as f32 / h as f32,
            l1: (up * 0.9 - right * 0.35 - fwd * 0.5).norm(),
            l2: (right * 0.6 - fwd * 0.4 - up * 0.2).norm(),
        }
    }
    fn ndc(&self, p: V3) -> (f32, f32, f32) {
        let q = self.view.point(p);
        let d = -q.z;
        (q.x / (d * self.tan * self.aspect), q.y / (d * self.tan), d)
    }
}

/// View name -> (yaw, pitch) degrees. Yaw 0 = looking at the front (north) face.
pub fn view_angles(view: &str) -> Result<(f32, f32)> {
    Ok(match view {
        "front" => (0.0, 0.0),
        "back" => (180.0, 0.0),
        "right" => (90.0, 0.0),
        "left" => (-90.0, 0.0),
        "top" => (0.0, 90.0),
        "bottom" => (0.0, -90.0),
        "iso" => (35.0, 28.0),
        "iso2" => (215.0, 28.0),
        other => {
            let (a, b) = other
                .split_once(',')
                .ok_or_else(|| anyhow!("unknown view '{other}' (front back left right top bottom iso iso2 quad or yaw,pitch)"))?;
            (crate::dsl::num(a)?, crate::dsl::num(b)?.clamp(-90.0, 90.0))
        }
    })
}

fn dir_of(yaw: f32, pitch: f32) -> V3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    v3(y.sin() * p.cos(), p.sin(), -y.cos() * p.cos())
}

fn tri_points(tris: &[Tri]) -> impl Iterator<Item = V3> + '_ {
    tris.iter().flat_map(|t| t.p)
}

fn fit_cam(points: &[V3], yaw: f32, pitch: f32, w: u32, h: u32, sphere: bool) -> Cam {
    let (lo, hi) = if points.is_empty() { (V3::ZERO, V3::ZERO) } else { crate::anim::aabb(points) };
    let c = (lo + hi) * 0.5;
    let radius = ((hi - lo).len() * 0.5).max(0.5);
    let dir = dir_of(yaw, pitch);
    let aspect = w as f32 / h as f32;
    let mut dist = radius / (FOV_DEG.to_radians() * 0.5).sin() / aspect.min(1.0);
    if !sphere {
        for _ in 0..5 {
            let cam = Cam::new(c + dir * dist, c, w, h);
            let mut mx = 0.0f32;
            for p in points {
                let (x, y, d) = cam.ndc(*p);
                if d <= 0.05 {
                    mx = 10.0;
                    break;
                }
                mx = mx.max(x.abs()).max(y.abs());
            }
            if mx <= 1e-6 {
                break;
            }
            dist *= (mx / FILL).max(0.2);
        }
    }
    Cam::new(c + dir * dist, c, w, h)
}

fn edge(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn raster(m: &Model, tris: &[Tri], cam: &Cam, w: usize, h: usize, bg: Option<Rgba>) -> Vec<[f32; 4]> {
    let mut col = vec![[0f32; 4]; w * h];
    if let Some(b) = bg {
        for y in 0..h {
            let k = 1.08 - 0.16 * (y as f32 / h as f32);
            let c = [b[0] as f32 / 255.0 * k, b[1] as f32 / 255.0 * k, b[2] as f32 / 255.0 * k, 1.0];
            col[y * w..(y + 1) * w].fill(c);
        }
    }
    let mut zb = vec![f32::INFINITY; w * h];
    for pass in 0..2 {
        for t in tris {
            let tex = &m.textures[t.tex].img;
            let s = t.p.map(|p| {
                let (x, y, d) = cam.ndc(p);
                ((x * 0.5 + 0.5) * w as f32, (0.5 - y * 0.5) * h as f32, d)
            });
            if s.iter().any(|v| v.2 < 0.05) {
                continue;
            }
            let p2 = s.map(|v| (v.0, v.1));
            let area = edge(p2[0], p2[1], p2[2]);
            if area.abs() < 1e-9 {
                continue;
            }
            let fx = |f: fn(f32, f32) -> f32, init: f32, sel: fn(&(f32, f32)) -> f32| p2.iter().map(sel).fold(init, f);
            let x0 = fx(f32::min, f32::INFINITY, |p| p.0).floor().max(0.0) as i64;
            let x1 = fx(f32::max, f32::NEG_INFINITY, |p| p.0).ceil().min(w as f32 - 1.0) as i64;
            let y0 = fx(f32::min, f32::INFINITY, |p| p.1).floor().max(0.0) as i64;
            let y1 = fx(f32::max, f32::NEG_INFINITY, |p| p.1).ceil().min(h as f32 - 1.0) as i64;
            if x1 < x0 || y1 < y0 {
                continue;
            }
            let n = if t.n.dot(cam.eye - t.p[0]) < 0.0 { -t.n } else { t.n };
            let lit = (0.45 + 0.5 * n.dot(cam.l1).max(0.0) + 0.2 * n.dot(cam.l2).max(0.0)).min(1.2);
            let iz = [1.0 / s[0].2, 1.0 / s[1].2, 1.0 / s[2].2];
            let (tw, th) = (tex.width() as f32, tex.height() as f32);
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let p = (px as f32 + 0.5, py as f32 + 0.5);
                    let b0 = edge(p2[1], p2[2], p) / area;
                    let b1 = edge(p2[2], p2[0], p) / area;
                    let b2 = 1.0 - b0 - b1;
                    if b0 < -1e-4 || b1 < -1e-4 || b2 < -1e-4 {
                        continue;
                    }
                    let izp = b0 * iz[0] + b1 * iz[1] + b2 * iz[2];
                    let depth = 1.0 / izp;
                    let i = py as usize * w + px as usize;
                    if depth >= zb[i] {
                        continue;
                    }
                    let u = (b0 * t.uv[0][0] * iz[0] + b1 * t.uv[1][0] * iz[1] + b2 * t.uv[2][0] * iz[2]) / izp;
                    let v = (b0 * t.uv[0][1] * iz[0] + b1 * t.uv[1][1] * iz[1] + b2 * t.uv[2][1] * iz[2]) / izp;
                    let tx = u.floor().max(t.rect[0].floor()).min(t.rect[2].ceil() - 1.0).clamp(0.0, tw - 1.0);
                    let ty = v.floor().max(t.rect[1].floor()).min(t.rect[3].ceil() - 1.0).clamp(0.0, th - 1.0);
                    let c = tex.get_pixel(tx as u32, ty as u32).0;
                    let a = c[3];
                    let rgb = [c[0] as f32 / 255.0 * lit, c[1] as f32 / 255.0 * lit, c[2] as f32 / 255.0 * lit];
                    if pass == 0 {
                        if a < 128 {
                            continue;
                        }
                        col[i] = [rgb[0], rgb[1], rgb[2], 1.0];
                        zb[i] = depth;
                    } else {
                        if !(8..128).contains(&a) {
                            continue;
                        }
                        let af = a as f32 / 255.0;
                        let d = col[i];
                        col[i] = [
                            d[0] * (1.0 - af) + rgb[0] * af,
                            d[1] * (1.0 - af) + rgb[1] * af,
                            d[2] * (1.0 - af) + rgb[2] * af,
                            d[3] + af * (1.0 - d[3]),
                        ];
                    }
                }
            }
        }
    }
    col
}

fn resolve(col: &[[f32; 4]], w: usize, h: usize, ss: usize) -> RgbaImage {
    let (ow, oh) = (w / ss, h / ss);
    RgbaImage::from_fn(ow as u32, oh as u32, |ox, oy| {
        let mut acc = [0f32; 4];
        for sy in 0..ss {
            for sx in 0..ss {
                let c = col[(oy as usize * ss + sy) * w + ox as usize * ss + sx];
                acc[0] += c[0] * c[3];
                acc[1] += c[1] * c[3];
                acc[2] += c[2] * c[3];
                acc[3] += c[3];
            }
        }
        let a = acc[3];
        if a <= 0.0 {
            return image::Rgba([0, 0, 0, 0]);
        }
        let to8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        image::Rgba([to8(acc[0] / a), to8(acc[1] / a), to8(acc[2] / a), to8(a / (ss * ss) as f32)])
    })
}

fn draw(m: &Model, tris: &[Tri], cam: &Cam, w: u32, h: u32, bg: Option<Rgba>) -> RgbaImage {
    let (sw, sh) = (w as usize * SSAA, h as usize * SSAA);
    let col = raster(m, tris, cam, sw, sh, bg);
    resolve(&col, sw, sh, SSAA)
}

fn find_anim<'a>(m: &'a Model, name: &str) -> Result<&'a Anim> {
    m.anims.iter().find(|a| a.name == name).ok_or_else(|| {
        let have: Vec<&str> = m.anims.iter().map(|a| a.name.as_str()).collect();
        anyhow!("no animation '{name}' (have: {})", if have.is_empty() { "none".into() } else { have.join(", ") })
    })
}

/// Single image. `view` may be `quad` (front, right, top, iso in a 2x2 sheet).
pub fn render_still(m: &Model, view: &str, w: u32, h: u32, bg: Option<Rgba>, anim_at: Option<(&str, f32)>) -> Result<RgbaImage> {
    if view == "quad" {
        let (hw, hh) = ((w / 2).max(1), (h / 2).max(1));
        let mut out = RgbaImage::new(hw * 2, hh * 2);
        for (k, v) in ["front", "right", "top", "iso"].iter().enumerate() {
            let sub = render_still(m, v, hw, hh, bg, anim_at)?;
            image::imageops::overlay(&mut out, &sub, (k as u32 % 2 * hw) as i64, (k as u32 / 2 * hh) as i64);
        }
        return Ok(out);
    }
    let (yaw, pitch) = view_angles(view)?;
    let anim = match anim_at {
        Some((n, t)) => {
            let a = find_anim(m, n)?;
            Some((a, sample_time(a, t)))
        }
        None => None,
    };
    let tris = build_tris(m, &bone_worlds(m, anim));
    let pts: Vec<V3> = tri_points(&tris).collect();
    let cam = fit_cam(&pts, yaw, pitch, w, h, false);
    Ok(draw(m, &tris, &cam, w, h, bg))
}

pub struct FrameOpts {
    pub view: String,
    pub w: u32,
    pub h: u32,
    pub bg: Option<Rgba>,
    pub fps: u32,
    pub turntable: Option<u32>,
    pub anim: Option<String>,
    pub spin: bool,
}

/// Turntable and/or animation frames with a stable camera.
pub fn render_frames(m: &Model, o: &FrameOpts) -> Result<Vec<RgbaImage>> {
    let anim = o.anim.as_deref().map(|n| find_anim(m, n)).transpose()?;
    let fps = o.fps.clamp(1, 60);
    let view = if o.view == "quad" { "iso" } else { o.view.as_str() };
    let (yaw0, pitch) = view_angles(view)?;
    let count = match (anim, o.turntable) {
        (Some(a), _) => ((a.length * fps as f32).round() as usize).max(1),
        (None, Some(n)) => n.max(1) as usize,
        (None, None) => 1,
    };
    if count > 2000 {
        bail!("too many frames ({count}); lower fps or turntable");
    }
    let spin = o.spin || o.turntable.is_some();
    let sets: Vec<Vec<Tri>> = (0..count)
        .map(|i| {
            let pose = anim.map(|a| (a, sample_time(a, i as f32 / fps as f32)));
            build_tris(m, &bone_worlds(m, pose))
        })
        .collect();
    let all: Vec<V3> = sets.iter().flat_map(|s| tri_points(s)).collect();
    let fixed = (!spin).then(|| fit_cam(&all, yaw0, pitch, o.w, o.h, false));
    Ok(sets
        .iter()
        .enumerate()
        .map(|(i, tris)| {
            let spun;
            let cam = match &fixed {
                Some(c) => c,
                None => {
                    spun = fit_cam(&all, yaw0 + 360.0 * i as f32 / count as f32, pitch, o.w, o.h, true);
                    &spun
                }
            };
            draw(m, tris, cam, o.w, o.h, o.bg)
        })
        .collect())
}

/// Save frames as .png (1 frame), .gif, .mp4/.webm (needs ffmpeg) or a folder of PNGs.
pub fn save_frames(frames: Vec<RgbaImage>, fps: u32, out: &Path) -> Result<String> {
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let n = frames.len();
    match ext.as_str() {
        "png" if n == 1 => frames[0].save(out)?,
        "png" => bail!("{n} frames: use .gif, .mp4 or a folder path"),
        "gif" => {
            use image::codecs::gif::{GifEncoder, Repeat};
            let file = std::fs::File::create(out).with_context(|| format!("create {}", out.display()))?;
            let mut enc = GifEncoder::new_with_speed(std::io::BufWriter::new(file), 10);
            enc.set_repeat(Repeat::Infinite)?;
            let ms = (1000 / fps.max(1)).max(20);
            for f in frames {
                enc.encode_frame(image::Frame::from_parts(f, 0, 0, image::Delay::from_numer_denom_ms(ms, 1)))?;
            }
        }
        "mp4" | "webm" => {
            let dir = std::env::temp_dir().join(format!("bbforge-{}", std::process::id()));
            write_seq(&frames, &dir)?;
            let status = std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-framerate", &fps.to_string(), "-i"])
                .arg(dir.join("f%04d.png"))
                .args(["-pix_fmt", "yuv420p", "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2"])
                .arg(out)
                .status();
            let _ = std::fs::remove_dir_all(&dir);
            match status {
                Ok(s) if s.success() => {}
                Ok(s) => bail!("ffmpeg failed ({s})"),
                Err(_) => bail!("ffmpeg not found on PATH; use .gif or a folder"),
            }
        }
        "" => write_seq(&frames, out)?,
        e => bail!("unsupported output '.{e}' (png gif mp4 webm or folder)"),
    }
    Ok(format!("wrote {} ({n} frame{})", out.display(), if n == 1 { "" } else { "s" }))
}

fn write_seq(frames: &[RgbaImage], dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (i, f) in frames.iter().enumerate() {
        f.save(dir.join(format!("f{i:04}.png")))?;
    }
    Ok(())
}
