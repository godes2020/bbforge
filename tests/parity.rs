//! Reference values captured from Blockbench 5.2.4 (THREE.Box3 of each cube mesh)
//! after loading the exported .bbmodel. Guards rotation / animation sign conventions.

use bbforge::anim::{aabb, bone_worlds, cube_corners, sample_time};
use bbforge::math::V3;
use bbforge::model::Model;

fn load(name: &str) -> Model {
    let p = format!("{}/examples/{name}.bbf", env!("CARGO_MANIFEST_DIR"));
    bbforge::load_file(std::path::Path::new(&p)).expect("example compiles")
}

fn bounds(m: &Model, anim: Option<(&str, f32)>, cube: &str) -> (V3, V3) {
    let a = anim.map(|(n, t)| {
        let a = m.anims.iter().find(|a| a.name == n).expect("anim");
        (a, sample_time(a, t))
    });
    let bw = bone_worlds(m, a);
    let c = &m.cubes[m.cube_by_name(cube).expect("cube")];
    aabb(&cube_corners(m, &bw, c))
}

fn assert_box(got: (V3, V3), lo: [f32; 3], hi: [f32; 3]) {
    let g = [got.0.x, got.0.y, got.0.z, got.1.x, got.1.y, got.1.z];
    let e = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
    for (a, b) in g.iter().zip(e.iter()) {
        assert!((a - b).abs() < 0.01, "got {g:?} expected {e:?}");
    }
}

#[test]
fn rest_pose_matches_blockbench() {
    let m = load("fox");
    assert_box(bounds(&m, None, "tail"), [-1.5, 7.641, 4.366], [1.5, 13.318, 11.978]);
    assert_box(bounds(&m, None, "tailtip"), [-1.5, 10.599, 10.71], [1.5, 14.163, 13.791]);
    assert_box(bounds(&m, None, "ear_r"), [0.5, 12.0, -8.0], [2.5, 14.0, -7.0]);
}

#[test]
fn walk_pose_matches_blockbench() {
    let m = load("fox");
    let at = Some(("walk", 0.2));
    assert_box(bounds(&m, at, "fleg_l"), [-3.0, 0.17, -3.866], [-1.0, 5.5, 0.366]);
    assert_box(bounds(&m, at, "fleg_r"), [1.0, 0.17, -6.366], [3.0, 5.5, -2.134]);
    assert_box(bounds(&m, at, "tail"), [-2.918, 7.641, 4.068], [1.599, 13.318, 12.137]);
}

#[test]
fn smooth_lid_matches_blockbench() {
    let m = load("chest");
    let at = Some(("open", 0.5));
    assert_box(bounds(&m, at, "lid"), [-7.0, 10.0, -4.468], [7.0, 22.126, 9.868]);
    assert_box(bounds(&m, at, "latch"), [-1.0, 15.573, -7.008], [1.0, 19.423, -3.895]);
}
