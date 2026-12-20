//! Export to Blockbench .bbmodel, format "free" (Generic Model), textures embedded.

use crate::math::V3;
use crate::model::*;
use crate::rng::{hash_str, Rng};
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};

fn r(x: f32) -> f64 {
    ((x as f64) * 10000.0).round() / 10000.0
}
fn r3(v: V3) -> Value {
    json!([r(v.x), r(v.y), r(v.z)])
}
fn fs(x: f32) -> String {
    let v = r(x);
    if v == 0.0 {
        "0".into()
    } else {
        format!("{v}")
    }
}

pub fn png_bytes(img: &image::RgbaImage) -> Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}

pub fn to_json(m: &Model) -> Result<Value> {
    let mut rng = Rng::new(m.seed ^ hash_str(&m.name));
    let bone_ids: Vec<String> = m.bones.iter().map(|_| rng.uuid()).collect();
    let cube_ids: Vec<String> = m.cubes.iter().map(|_| rng.uuid()).collect();

    let elements: Vec<Value> = m.cubes.iter().zip(&cube_ids).map(|(c, id)| cube_json(c, id)).collect();
    let mut outliner: Vec<Value> = m
        .cubes
        .iter()
        .zip(&cube_ids)
        .filter(|(c, _)| c.bone.is_none())
        .map(|(_, id)| json!(id))
        .collect();
    for b in m.roots() {
        outliner.push(group_json(m, b, &bone_ids, &cube_ids));
    }

    let mut textures = Vec::new();
    for t in &m.textures {
        let src = format!("data:image/png;base64,{}", STANDARD.encode(png_bytes(&t.img)?));
        textures.push(json!({
            "path": "", "name": t.name, "folder": "", "namespace": "", "id": textures.len().to_string(),
            "width": t.img.width(), "height": t.img.height(), "uv_width": r(t.uv_w), "uv_height": r(t.uv_h),
            "particle": false, "use_as_default": false, "layers_enabled": false, "sync_to_project": "",
            "render_mode": "default", "render_sides": "auto", "frame_time": 1, "frame_order_type": "loop",
            "frame_order": "", "frame_interpolate": false, "visible": true, "internal": true, "saved": false,
            "uuid": rng.uuid(), "relative_path": "", "source": src
        }));
    }

    let animations: Vec<Value> = m.anims.iter().map(|a| anim_json(m, a, &bone_ids, &mut rng)).collect();
    let (rw, rh) = m.textures.first().map(|t| (r(t.uv_w), r(t.uv_h))).unwrap_or((16.0, 16.0));

    Ok(json!({
        "meta": { "format_version": "4.10", "model_format": "free", "box_uv": false },
        "name": m.name,
        "model_identifier": "",
        "visible_box": [1, 1, 0],
        "variable_placeholders": "",
        "variable_placeholder_buttons": [],
        "timeline_setups": [],
        "unhandled_root_fields": {},
        "resolution": { "width": rw, "height": rh },
        "elements": elements,
        "outliner": outliner,
        "textures": textures,
        "animations": animations
    }))
}

fn cube_json(c: &Cube, id: &str) -> Value {
    let mut faces = Map::new();
    for f in ALL_FACES {
        let fc = &c.faces[f.idx()];
        let v = if fc.enabled {
            let mut o = json!({ "uv": [r(fc.uv[0]), r(fc.uv[1]), r(fc.uv[2]), r(fc.uv[3])], "texture": fc.tex });
            if fc.rot != 0 {
                o["rotation"] = json!(fc.rot);
            }
            o
        } else {
            json!({ "uv": [0, 0, 0, 0], "texture": null })
        };
        faces.insert(f.name().into(), v);
    }
    json!({
        "name": c.name, "box_uv": false, "rescale": false, "locked": false, "light_emission": 0,
        "render_order": "default", "allow_mirror_modeling": true,
        "from": r3(c.from), "to": r3(c.to), "autouv": 0, "color": 0, "inflate": r(c.inflate),
        "rotation": r3(c.rotation), "origin": r3(c.origin), "faces": faces, "type": "cube", "uuid": id
    })
}

fn group_json(m: &Model, b: usize, bids: &[String], cids: &[String]) -> Value {
    let mut children: Vec<Value> = m.bone_cubes(b).into_iter().map(|i| json!(cids[i])).collect();
    for k in m.children(b) {
        children.push(group_json(m, k, bids, cids));
    }
    let bone = &m.bones[b];
    json!({
        "name": bone.name, "origin": r3(bone.origin), "rotation": r3(bone.rotation), "color": 0,
        "uuid": bids[b], "export": true, "mirror_uv": false, "isOpen": true, "locked": false,
        "visibility": true, "autouv": 0, "selected": false, "children": children
    })
}

fn anim_json(m: &Model, a: &Anim, bids: &[String], rng: &mut Rng) -> Value {
    let mut animators = Map::new();
    for tr in &a.tracks {
        let entry = animators
            .entry(bids[tr.bone].clone())
            .or_insert_with(|| json!({ "name": m.bones[tr.bone].name, "type": "bone", "keyframes": [] }));
        let Some(kfs) = entry["keyframes"].as_array_mut() else { continue };
        for k in &tr.keys {
            let interp = match k.interp {
                Interp::Linear => "linear",
                Interp::Smooth => "catmullrom",
                Interp::Step => "step",
            };
            kfs.push(json!({
                "channel": tr.ch.bb_name(),
                "data_points": [{ "x": fs(k.v.x), "y": fs(k.v.y), "z": fs(k.v.z) }],
                "uuid": rng.uuid(), "time": r(k.t), "color": -1, "interpolation": interp
            }));
        }
    }
    let lp = match a.mode {
        LoopMode::Loop => "loop",
        LoopMode::Once => "once",
        LoopMode::Hold => "hold",
    };
    json!({
        "uuid": rng.uuid(), "name": a.name, "loop": lp, "override": false, "length": r(a.length),
        "snapping": 24, "selected": false, "anim_time_update": "", "blend_weight": "",
        "start_delay": "", "loop_delay": "", "animators": animators
    })
}
