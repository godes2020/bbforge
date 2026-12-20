//! Keyframe evaluation and posing, matching Blockbench's runtime:
//! Euler ZYX, animation rotation x/y subtracted and z added, position x negated.

use crate::math::{v3, M4, V3};
use crate::model::*;

pub fn sample_time(a: &Anim, t: f32) -> f32 {
    match a.mode {
        LoopMode::Loop if a.length > 0.0 => t.rem_euclid(a.length),
        LoopMode::Loop => 0.0,
        LoopMode::Once | LoopMode::Hold => t.clamp(0.0, a.length),
    }
}

fn catmull(p0: V3, p1: V3, p2: V3, p3: V3, t: f32) -> V3 {
    let t2 = t * t;
    let t3 = t2 * t;
    (p1 * 2.0 + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3)
        * 0.5
}

/// Value of a keyframe list at time `t` (keys sorted by time).
pub fn eval(keys: &[Key], t: f32, def: V3) -> V3 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return def;
    };
    if t <= first.t {
        return first.v;
    }
    if t >= last.t {
        return last.v;
    }
    let i = keys.windows(2).position(|w| t >= w[0].t && t < w[1].t).unwrap_or(0);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let span = (b.t - a.t).max(1e-6);
    let f = (t - a.t) / span;
    match (a.interp, b.interp) {
        (Interp::Step, _) => a.v,
        (Interp::Smooth, _) | (_, Interp::Smooth) => {
            let p0 = if i > 0 { keys[i - 1].v } else { a.v };
            let p3 = keys.get(i + 2).map(|k| k.v).unwrap_or(b.v);
            catmull(p0, a.v, b.v, p3, f)
        }
        _ => a.v + (b.v - a.v) * f,
    }
}

/// World matrix of every bone. Requires parents to precede children.
pub fn bone_worlds(m: &Model, anim: Option<(&Anim, f32)>) -> Vec<M4> {
    let mut out: Vec<M4> = Vec::with_capacity(m.bones.len());
    for (i, b) in m.bones.iter().enumerate() {
        let (pm, po) = match b.parent {
            Some(p) if p < i => (out[p], m.bones[p].origin),
            _ => (M4::IDENTITY, V3::ZERO),
        };
        let mut pos = b.origin - po;
        let mut rot = b.rotation;
        let mut scl = V3::ONE;
        if let Some((a, t)) = anim {
            for tr in a.tracks.iter().filter(|tr| tr.bone == i) {
                match tr.ch {
                    Channel::Rot => {
                        let v = eval(&tr.keys, t, V3::ZERO);
                        rot = v3(rot.x - v.x, rot.y - v.y, rot.z + v.z);
                    }
                    Channel::Pos => {
                        let v = eval(&tr.keys, t, V3::ZERO);
                        pos = v3(pos.x - v.x, pos.y + v.y, pos.z + v.z);
                    }
                    Channel::Scale => scl = eval(&tr.keys, t, V3::ONE),
                }
            }
        }
        out.push(pm * M4::translate(pos) * M4::euler_zyx_deg(rot) * M4::scale(scl));
    }
    out
}

pub fn cube_world(m: &Model, bw: &[M4], c: &Cube) -> M4 {
    let (bm, bo) = match c.bone {
        Some(b) if b < bw.len() => (bw[b], m.bones[b].origin),
        _ => (M4::IDENTITY, V3::ZERO),
    };
    bm * M4::translate(c.origin - bo) * M4::euler_zyx_deg(c.rotation)
}

/// Inflated local box of a cube, relative to its pivot.
pub fn cube_local_box(c: &Cube) -> (V3, V3) {
    let inf = v3(c.inflate, c.inflate, c.inflate);
    (c.from - c.origin - inf, c.to - c.origin + inf)
}

pub fn cube_corners(m: &Model, bw: &[M4], c: &Cube) -> [V3; 8] {
    let mw = cube_world(m, bw, c);
    let (lo, hi) = cube_local_box(c);
    std::array::from_fn(|k| {
        let p = v3(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        mw.point(p)
    })
}

pub fn aabb(pts: &[V3]) -> (V3, V3) {
    let inf = f32::INFINITY;
    pts.iter()
        .fold((v3(inf, inf, inf), v3(-inf, -inf, -inf)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}
