//! Load an existing .bbmodel (cubes, groups, textures, bone animations) for render / inspect.

use crate::math::{v3, V3};
use crate::model::*;
use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::collections::HashMap;

fn f(v: &Value, d: f32) -> f32 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(d as f64) as f32,
        Value::String(s) => s.trim().parse().unwrap_or(d),
        _ => d,
    }
}
fn arr3(v: &Value, d: V3) -> V3 {
    match v.as_array() {
        Some(a) if a.len() >= 3 => v3(f(&a[0], 0.0), f(&a[1], 0.0), f(&a[2], 0.0)),
        _ => d,
    }
}

pub fn from_bbmodel(src: &str) -> Result<Model> {
    let j: Value = serde_json::from_str(src).context("not valid .bbmodel JSON")?;
    let mut m = Model { name: j["name"].as_str().unwrap_or("model").to_string(), ..Model::default() };
    let rw = f(&j["resolution"]["width"], 16.0);
    let rh = f(&j["resolution"]["height"], 16.0);

    if let Some(arr) = j["textures"].as_array() {
        for t in arr {
            m.textures.push(load_texture(t, rw, rh, &mut m.warnings));
        }
    }

    let mut el_map: HashMap<String, usize> = HashMap::new();
    if let Some(arr) = j["elements"].as_array() {
        for e in arr {
            let ty = e["type"].as_str().unwrap_or("cube");
            if ty != "cube" {
                if ty != "locator" && ty != "null_object" {
                    m.warnings.push(format!("skipped {ty} element '{}'", e["name"].as_str().unwrap_or("?")));
                }
                continue;
            }
            let mut c = Cube::new(
                e["name"].as_str().unwrap_or("cube").to_string(),
                arr3(&e["from"], V3::ZERO),
                arr3(&e["to"], V3::ZERO),
                arr3(&e["origin"], V3::ZERO),
                None,
            );
            c.rotation = arr3(&e["rotation"], V3::ZERO);
            c.inflate = f(&e["inflate"], 0.0);
            let visible = e["visibility"].as_bool().unwrap_or(true);
            for d in ALL_FACES {
                let fj = &e["faces"][d.name()];
                let face = &mut c.faces[d.idx()];
                let tex = fj["texture"].as_u64().map(|t| t as usize);
                face.enabled = visible && tex.is_some_and(|t| t < m.textures.len());
                face.tex = tex.unwrap_or(0);
                if let Some(uv) = fj["uv"].as_array().filter(|a| a.len() >= 4) {
                    face.uv = [f(&uv[0], 0.0), f(&uv[1], 0.0), f(&uv[2], 0.0), f(&uv[3], 0.0)];
                }
                face.rot = fj["rotation"].as_u64().unwrap_or(0) as u16 % 360;
            }
            if let Some(id) = e["uuid"].as_str() {
                el_map.insert(id.to_string(), m.cubes.len());
            }
            m.cubes.push(c);
        }
    }

    let mut bone_map: HashMap<String, usize> = HashMap::new();
    if let Some(arr) = j["outliner"].as_array() {
        for node in arr {
            walk(node, None, &mut m, &el_map, &mut bone_map);
        }
    }

    if let Some(arr) = j["animations"].as_array() {
        for a in arr {
            m.anims.push(load_anim(a, &m, &bone_map));
        }
    }
    Ok(m)
}

fn load_texture(t: &Value, rw: f32, rh: f32, warnings: &mut Vec<String>) -> Texture {
    let name = t["name"].as_str().unwrap_or("texture").to_string();
    let img = t["source"]
        .as_str()
        .and_then(|s| s.split_once(','))
        .and_then(|(_, b64)| STANDARD.decode(b64).ok())
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
        .map(|i| i.to_rgba8());
    let img = img.unwrap_or_else(|| {
        warnings.push(format!("texture '{name}' not embedded; using checker"));
        image::RgbaImage::from_fn(16, 16, |x, y| {
            if (x / 4 + y / 4) % 2 == 0 {
                image::Rgba([255, 0, 255, 255])
            } else {
                image::Rgba([20, 20, 20, 255])
            }
        })
    });
    Texture { name, uv_w: f(&t["uv_width"], rw), uv_h: f(&t["uv_height"], rh), img }
}

fn walk(
    node: &Value,
    parent: Option<usize>,
    m: &mut Model,
    el: &HashMap<String, usize>,
    bones: &mut HashMap<String, usize>,
) {
    if let Some(id) = node.as_str() {
        if let Some(&ci) = el.get(id) {
            m.cubes[ci].bone = parent;
        }
        return;
    }
    m.bones.push(Bone {
        name: node["name"].as_str().unwrap_or("group").to_string(),
        origin: arr3(&node["origin"], V3::ZERO),
        rotation: arr3(&node["rotation"], V3::ZERO),
        parent,
        mirror: false,
    });
    let bi = m.bones.len() - 1;
    if let Some(id) = node["uuid"].as_str() {
        bones.insert(id.to_string(), bi);
    }
    if let Some(kids) = node["children"].as_array() {
        for k in kids {
            walk(k, Some(bi), m, el, bones);
        }
    }
}

fn load_anim(a: &Value, m: &Model, bones: &HashMap<String, usize>) -> Anim {
    let mode = match a["loop"].as_str() {
        Some("loop") => LoopMode::Loop,
        Some("hold") => LoopMode::Hold,
        _ => LoopMode::Once,
    };
    let mut tracks = Vec::new();
    if let Some(animators) = a["animators"].as_object() {
        for (uuid, an) in animators {
            let bone = bones
                .get(uuid)
                .copied()
                .or_else(|| an["name"].as_str().and_then(|n| m.bone_by_name(n)));
            let (Some(bone), Some(kfs)) = (bone, an["keyframes"].as_array()) else { continue };
            for ch in [Channel::Rot, Channel::Pos, Channel::Scale] {
                let def = if ch == Channel::Scale { 1.0 } else { 0.0 };
                let mut keys: Vec<Key> = kfs
                    .iter()
                    .filter(|k| k["channel"].as_str() == Some(ch.bb_name()))
                    .map(|k| {
                        let dp = &k["data_points"][0];
                        Key {
                            t: f(&k["time"], 0.0),
                            v: v3(f(&dp["x"], def), f(&dp["y"], def), f(&dp["z"], def)),
                            interp: match k["interpolation"].as_str() {
                                Some("catmullrom") => Interp::Smooth,
                                Some("step") => Interp::Step,
                                _ => Interp::Linear,
                            },
                        }
                    })
                    .collect();
                if keys.is_empty() {
                    continue;
                }
                keys.sort_by(|x, y| x.t.total_cmp(&y.t));
                tracks.push(Track { bone, ch, keys });
            }
        }
    }
    Anim {
        name: a["name"].as_str().unwrap_or("animation").to_string(),
        length: f(&a["length"], 1.0).max(0.01),
        mode,
        tracks,
    }
}
