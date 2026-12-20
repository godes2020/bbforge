//! Cheap structural checks. Silent when the model is clean (zero extra tokens).

use crate::anim::{aabb, bone_worlds, cube_corners};
use crate::math::V3;
use crate::model::Model;

const TOUCH_EPS: f32 = 0.05;
const MAX_LIST: usize = 6;

fn overlap(a: (V3, V3), b: (V3, V3)) -> bool {
    a.0.x <= b.1.x + TOUCH_EPS
        && b.0.x <= a.1.x + TOUCH_EPS
        && a.0.y <= b.1.y + TOUCH_EPS
        && b.0.y <= a.1.y + TOUCH_EPS
        && a.0.z <= b.1.z + TOUCH_EPS
        && b.0.z <= a.1.z + TOUCH_EPS
}

fn list(v: &[String]) -> String {
    let mut s = v.iter().take(MAX_LIST).cloned().collect::<Vec<_>>().join(", ");
    if v.len() > MAX_LIST {
        s.push_str(&format!(" +{} more", v.len() - MAX_LIST));
    }
    s
}

pub fn lint(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    let bw = bone_worlds(m, None);
    let boxes: Vec<(V3, V3)> = m.cubes.iter().map(|c| aabb(&cube_corners(m, &bw, c))).collect();

    if boxes.len() > 1 {
        let floating: Vec<String> = (0..boxes.len())
            .filter(|&i| !(0..boxes.len()).any(|j| j != i && overlap(boxes[i], boxes[j])))
            .map(|i| m.cubes[i].name.clone())
            .collect();
        if !floating.is_empty() {
            out.push(format!("floating (touch nothing): {}", list(&floating)));
        }
    }

    let mut dups = Vec::new();
    for i in 0..m.cubes.len() {
        for j in i + 1..m.cubes.len() {
            let (a, b) = (&m.cubes[i], &m.cubes[j]);
            if a.from == b.from && a.to == b.to && a.rotation == b.rotation && a.bone == b.bone {
                dups.push(format!("{}={}", a.name, b.name));
            }
        }
    }
    if !dups.is_empty() {
        out.push(format!("duplicate boxes: {}", list(&dups)));
    }

    for a in &m.anims {
        let late = a.tracks.iter().flat_map(|t| t.keys.last()).any(|k| k.t > a.length + 1e-3);
        if late {
            out.push(format!("anim '{}': keyframes beyond length {}s", a.name, a.length));
        }
    }
    out
}
