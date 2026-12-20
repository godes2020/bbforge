//! In-memory model: bones (Blockbench groups), cubes, faces, animations, textures.
//! Coordinates are absolute rest-pose pixels, exactly like a .bbmodel file.

use crate::color::Rgba;
use crate::math::{v3, V3};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaceDir {
    North = 0,
    East = 1,
    South = 2,
    West = 3,
    Up = 4,
    Down = 5,
}

pub const ALL_FACES: [FaceDir; 6] = [
    FaceDir::North,
    FaceDir::East,
    FaceDir::South,
    FaceDir::West,
    FaceDir::Up,
    FaceDir::Down,
];

impl FaceDir {
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        match self {
            FaceDir::North => "north",
            FaceDir::East => "east",
            FaceDir::South => "south",
            FaceDir::West => "west",
            FaceDir::Up => "up",
            FaceDir::Down => "down",
        }
    }
    pub fn mirror_x(self) -> FaceDir {
        match self {
            FaceDir::East => FaceDir::West,
            FaceDir::West => FaceDir::East,
            f => f,
        }
    }
    /// `n s e w u d`, full names, `top bottom sides all`, comma lists (`n,e`).
    pub fn parse_group(s: &str) -> Option<Vec<FaceDir>> {
        let mut out = Vec::new();
        for part in s.split(',') {
            let fs: &[FaceDir] = match part {
                "n" | "north" | "front" => &[FaceDir::North],
                "s" | "south" | "back" => &[FaceDir::South],
                "e" | "east" => &[FaceDir::East],
                "w" | "west" => &[FaceDir::West],
                "u" | "up" | "top" => &[FaceDir::Up],
                "d" | "down" | "bottom" => &[FaceDir::Down],
                "sides" => &[FaceDir::North, FaceDir::East, FaceDir::South, FaceDir::West],
                "all" => &ALL_FACES,
                _ => return None,
            };
            out.extend_from_slice(fs);
        }
        Some(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Plain,
    Skin,
    Wood,
    Bark,
    Stone,
    Brick,
    Metal,
    Fur,
    Cloth,
    Grass,
    Leaves,
    Glass,
    Scales,
}

pub const MATERIAL_NAMES: &str = "plain skin wood bark stone brick metal fur cloth grass leaves glass scales";

impl Material {
    pub fn parse(s: &str) -> Option<Material> {
        Some(match s {
            "plain" => Material::Plain,
            "skin" => Material::Skin,
            "wood" | "planks" => Material::Wood,
            "bark" | "log" => Material::Bark,
            "stone" | "rock" => Material::Stone,
            "brick" => Material::Brick,
            "metal" | "iron" => Material::Metal,
            "fur" | "hair" => Material::Fur,
            "cloth" | "fabric" => Material::Cloth,
            "grass" => Material::Grass,
            "leaves" | "foliage" => Material::Leaves,
            "glass" => Material::Glass,
            "scales" => Material::Scales,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub enum PaintOp {
    Rect { x: i32, y: i32, w: i32, h: i32, c: Rgba },
    /// `None` cells keep the underlying pixel.
    Px { x: i32, y: i32, rows: Vec<Vec<Option<Rgba>>> },
}

#[derive(Clone, Debug)]
pub struct Face {
    pub enabled: bool,
    pub color: Rgba,
    pub mat: Option<Material>,
    pub ops: Vec<PaintOp>,
    /// [u1, v1, u2, v2] in the texture's uv space.
    pub uv: [f32; 4],
    pub tex: usize,
    /// Blockbench face uv rotation in degrees (0/90/180/270).
    pub rot: u16,
}

impl Default for Face {
    fn default() -> Self {
        Face {
            enabled: true,
            color: [160, 160, 160, 255],
            mat: None,
            ops: Vec::new(),
            uv: [0.0; 4],
            tex: 0,
            rot: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cube {
    pub name: String,
    pub from: V3,
    pub to: V3,
    pub origin: V3,
    pub rotation: V3,
    pub inflate: f32,
    pub faces: [Face; 6],
    pub mat: Material,
    pub bone: Option<usize>,
    /// Shares texture space with another cube; `true` = mirrored (flipped u, east/west swapped).
    pub uv_src: Option<(usize, bool)>,
    /// `mx` flag: create a mirrored copy during finalize.
    pub mirror: bool,
}

impl Cube {
    pub fn new(name: String, from: V3, to: V3, origin: V3, bone: Option<usize>) -> Self {
        Cube {
            name,
            from,
            to,
            origin,
            rotation: V3::ZERO,
            inflate: 0.0,
            faces: std::array::from_fn(|_| Face::default()),
            mat: Material::Plain,
            bone,
            uv_src: None,
            mirror: false,
        }
    }
    pub fn size(&self) -> V3 {
        self.to - self.from
    }
    /// Face size in model units (width, height) as seen in its uv.
    pub fn face_size(&self, f: FaceDir) -> (f32, f32) {
        let s = self.size();
        match f {
            FaceDir::North | FaceDir::South => (s.x, s.y),
            FaceDir::East | FaceDir::West => (s.z, s.y),
            FaceDir::Up | FaceDir::Down => (s.x, s.z),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub origin: V3,
    pub rotation: V3,
    pub parent: Option<usize>,
    pub mirror: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Channel {
    Rot,
    Pos,
    Scale,
}

impl Channel {
    pub fn bb_name(self) -> &'static str {
        match self {
            Channel::Rot => "rotation",
            Channel::Pos => "position",
            Channel::Scale => "scale",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Linear,
    Smooth,
    Step,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub t: f32,
    pub v: V3,
    pub interp: Interp,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub bone: usize,
    pub ch: Channel,
    pub keys: Vec<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    Loop,
    Once,
    Hold,
}

#[derive(Clone, Debug)]
pub struct Anim {
    pub name: String,
    pub length: f32,
    pub mode: LoopMode,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub name: String,
    pub img: RgbaImage,
    pub uv_w: f32,
    pub uv_h: f32,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    /// Requested atlas size (0 = auto).
    pub tex_w: u32,
    pub tex_h: u32,
    pub ppu: f32,
    pub seed: u64,
    pub noise: f32,
    pub edge: f32,
    pub bones: Vec<Bone>,
    pub cubes: Vec<Cube>,
    pub anims: Vec<Anim>,
    pub textures: Vec<Texture>,
    pub warnings: Vec<String>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            name: "model".into(),
            tex_w: 0,
            tex_h: 0,
            ppu: 1.0,
            seed: 1,
            noise: 0.05,
            edge: 0.0,
            bones: Vec::new(),
            cubes: Vec::new(),
            anims: Vec::new(),
            textures: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

impl Model {
    pub fn bone_by_name(&self, n: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == n)
    }
    pub fn cube_by_name(&self, n: &str) -> Option<usize> {
        self.cubes.iter().position(|c| c.name == n)
    }
    pub fn children(&self, b: usize) -> Vec<usize> {
        (0..self.bones.len()).filter(|&i| self.bones[i].parent == Some(b)).collect()
    }
    pub fn bone_cubes(&self, b: usize) -> Vec<usize> {
        (0..self.cubes.len()).filter(|&i| self.cubes[i].bone == Some(b)).collect()
    }
    pub fn roots(&self) -> Vec<usize> {
        (0..self.bones.len()).filter(|&i| self.bones[i].parent.is_none()).collect()
    }

    fn unique_bone_name(&self, n: String) -> String {
        let mut s = n;
        while self.bone_by_name(&s).is_some() {
            s.push_str("_m");
        }
        s
    }
    pub fn unique_cube_name(&self, n: String) -> String {
        let mut s = n;
        while self.cube_by_name(&s).is_some() {
            s.push_str("_m");
        }
        s
    }

    /// Mirror copy of a cube across x = 0, placed in `bone`. Shares (flipped) texture space.
    pub fn mirror_cube(&mut self, ci: usize, bone: Option<usize>) -> usize {
        let c = self.cubes[ci].clone();
        let src = match c.uv_src {
            Some((o, f)) => (o, !f),
            None => (ci, true),
        };
        let mut faces = c.faces.clone();
        faces.swap(FaceDir::East.idx(), FaceDir::West.idx());
        let name = self.unique_cube_name(mirror_name(&c.name));
        self.cubes.push(Cube {
            name,
            from: v3(-c.to.x, c.from.y, c.from.z),
            to: v3(-c.from.x, c.to.y, c.to.z),
            origin: c.origin.mirror_x(),
            rotation: v3(c.rotation.x, -c.rotation.y, -c.rotation.z),
            inflate: c.inflate,
            faces,
            mat: c.mat,
            bone,
            uv_src: Some(src),
            mirror: false,
        });
        self.cubes.len() - 1
    }

    pub fn expand_cube_mirrors(&mut self) {
        for ci in 0..self.cubes.len() {
            if self.cubes[ci].mirror {
                self.cubes[ci].mirror = false;
                let b = self.cubes[ci].bone;
                self.mirror_cube(ci, b);
            }
        }
    }

    fn mirror_bone_rec(&mut self, b: usize, parent: Option<usize>) {
        let src = self.bones[b].clone();
        let name = self.unique_bone_name(mirror_name(&src.name));
        self.bones.push(Bone {
            name,
            origin: src.origin.mirror_x(),
            rotation: v3(src.rotation.x, -src.rotation.y, -src.rotation.z),
            parent,
            mirror: false,
        });
        let ni = self.bones.len() - 1;
        for c in self.bone_cubes(b) {
            self.mirror_cube(c, Some(ni));
        }
        for k in self.children(b) {
            self.mirror_bone_rec(k, Some(ni));
        }
    }

    pub fn expand_bone_mirrors(&mut self) {
        for b in 0..self.bones.len() {
            if self.bones[b].mirror {
                self.bones[b].mirror = false;
                let p = self.bones[b].parent;
                self.mirror_bone_rec(b, p);
            }
        }
    }
}

/// `arm_l` -> `arm_r`, `leftEye` -> `rightEye`, `leg_l2` -> `leg_r2`, else `name_m`.
pub fn mirror_name(n: &str) -> String {
    let stem = n.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &n[stem.len()..];
    for (a, b) in [("_l", "_r"), ("_r", "_l"), ("_L", "_R"), ("_R", "_L")] {
        if let Some(s) = stem.strip_suffix(a) {
            return format!("{s}{b}{digits}");
        }
    }
    for (a, b) in [("left", "right"), ("right", "left"), ("Left", "Right"), ("Right", "Left")] {
        if n.contains(a) {
            return n.replacen(a, b, 1);
        }
    }
    format!("{n}_m")
}
