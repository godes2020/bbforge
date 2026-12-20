use bbforge::model::FaceDir;
use bbforge::{compile, render};

const ARM: &str = "model t tex 32x32
pal r=#f00
bone arm_l @-4,10,0 mirror
  box arm_l -6,0,-1 2x10x2 c #888 e=$r
  face arm_l.n px \"r.r\"
";

#[test]
fn mirror_creates_named_copy_with_flipped_uv() {
    let m = compile(ARM).unwrap();
    let a = &m.cubes[m.cube_by_name("arm_l").unwrap()];
    let b = &m.cubes[m.cube_by_name("arm_r").unwrap()];
    assert_eq!(m.bone_by_name("arm_r").map(|i| m.bones[i].origin.x), Some(4.0));
    assert_eq!((b.from.x, b.to.x), (4.0, 6.0));
    let (an, bn) = (a.faces[FaceDir::North.idx()].uv, b.faces[FaceDir::North.idx()].uv);
    assert_eq!([bn[0], bn[2]], [an[2], an[0]], "north u flipped");
    assert_eq!(b.faces[FaceDir::West.idx()].uv, {
        let mut e = a.faces[FaceDir::East.idx()].uv;
        e.swap(0, 2);
        e
    });
}

#[test]
fn painted_pixels_land_in_face_region() {
    let m = compile(ARM).unwrap();
    let a = &m.cubes[m.cube_by_name("arm_l").unwrap()];
    let uv = a.faces[FaceDir::North.idx()].uv;
    let px = m.textures[0].img.get_pixel(uv[0] as u32, uv[1] as u32).0;
    assert_eq!(&px[..3], &[255, 0, 0]);
    let keep = m.textures[0].img.get_pixel(uv[0] as u32 + 1, uv[1] as u32).0;
    assert_ne!(&keep[..3], &[255, 0, 0]);
}

#[test]
fn errors_carry_line_numbers() {
    let e = compile("model x\nbone a\n  box 0,0,0 1x1\n").unwrap_err().to_string();
    assert!(e.starts_with("line 3:"), "{e}");
    let e = compile("model x\nanim a 1s\n  nope rx 0:1\n").unwrap_err().to_string();
    assert!(e.contains("unknown bone 'nope'"), "{e}");
}

#[test]
fn plane_has_only_two_faces() {
    let m = compile("model p\nbone b\n  box leaf 0,0,0 4x4x0 mat leaves").unwrap();
    let on: Vec<bool> = m.cubes[0].faces.iter().map(|f| f.enabled).collect();
    assert_eq!(on, vec![true, false, true, false, false, false]);
}

#[test]
fn floating_box_is_warned() {
    let m = compile("model f\nbone b\n  box a 0,0,0 1x1x1\n  box far 10,10,10 1x1x1").unwrap();
    assert!(m.warnings.iter().any(|w| w.contains("floating")));
}

#[test]
fn axis_tracks_merge_into_one_channel() {
    let m = compile("model a\nbone b\n  box 0,0,0 1x1x1\nanim x 1s\n  b rx 0:0 1:10\n  b rz 0.5:20").unwrap();
    let t = &m.anims[0].tracks;
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].keys.len(), 3);
    assert!((t[0].keys[1].v.x - 5.0).abs() < 1e-4 && (t[0].keys[1].v.z - 20.0).abs() < 1e-4);
}

#[test]
fn export_import_roundtrip() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/fox.bbf")).unwrap();
    let m = compile(&src).unwrap();
    let j = bbforge::bbmodel::to_json(&m).unwrap();
    assert_eq!(j["meta"]["model_format"], "free");
    let back = bbforge::import::from_bbmodel(&j.to_string()).unwrap();
    assert_eq!(back.cubes.len(), m.cubes.len());
    assert_eq!(back.bones.len(), m.bones.len());
    assert_eq!(back.anims.len(), 2);
    assert_eq!(back.textures[0].img, m.textures[0].img);
    for (a, b) in m.cubes.iter().zip(&back.cubes) {
        assert_eq!(a.faces[0].uv, b.faces[0].uv);
    }
}

#[test]
fn render_draws_model_over_background() {
    let m = compile("model r\nbone b\n  box 0,0,0 4x4x4 c #f00").unwrap();
    let img = render::render_still(&m, "front", 64, 64, None, None).unwrap();
    let center = img.get_pixel(32, 32).0;
    assert!(center[0] > 100 && center[3] == 255, "{center:?}");
    assert_eq!(img.get_pixel(0, 0).0[3], 0, "transparent corner");
    let q = render::render_still(&m, "quad", 64, 64, None, None).unwrap();
    assert_eq!(q.dimensions(), (64, 64));
}
