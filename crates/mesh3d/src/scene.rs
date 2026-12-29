use crate::{Mesh,V3};
pub use crate::render::{Face,Tri};
use serde::{Serialize,Deserialize};

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct Pose {
    pub pos: V3,
    pub rot: V3,
    pub scale: f32,
    /// How the motion from this key to the next is eased: (family, direction); unset is linear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<[u8;2]>,
}

/// The named curve of an ease, the same ones 2D tweens use.
pub fn curve(ease: [u8;2]) -> Option<(craft_ease::EaseFamily,craft_ease::EaseDir)> {
    Some((*craft_ease::EaseFamily::ALL.get(usize::from(ease[0]))?,*craft_ease::EaseDir::ALL.get(usize::from(ease[1]))?))
}
impl Default for Pose {
    fn default() -> Self { Self{pos: [0.0;3], rot: [0.0;3], scale: 1.0, ease: None} }
}
impl Pose {
    pub fn apply(&self,p: V3) -> V3 {
        let mut v = p.map(|c| c*self.scale);
        for a in 0..3 {
            let (s,c) = self.rot[a].to_radians().sin_cos();
            let (y,z) = ((a+1)%3,(a+2)%3);
            let (py,pz) = (v[y],v[z]);
            v[y] = py*c-pz*s;
            v[z] = py*s+pz*c;
        }
        [0,1,2].map(|a| v[a]+self.pos[a])
    }
}

pub const TOON: [u8;3] = [242,158,77];

pub type Keys = std::collections::BTreeMap<u32,Pose>;

// eased tween between the keys around a frame, held outside them
pub fn pose_at(keys: &Keys,f: u32) -> Option<Pose> {
    let prev = keys.range(..=f).next_back();
    let next = keys.range(f..).next();
    match (prev,next) {
        (Some((&a,p)),Some((&b,q))) if a!=b => {
            let mut t = (f-a) as f32/(b-a) as f32;
            if let Some((family,dir)) = p.ease.and_then(curve) {
                t = craft_ease::Easing::preset(family,dir).apply(f64::from(t)) as f32;
            }
            let mix = |x: V3,y: V3| [0,1,2].map(|i| x[i]+(y[i]-x[i])*t);
            Some(Pose{pos: mix(p.pos,q.pos), rot: mix(p.rot,q.rot), scale: p.scale+(q.scale-p.scale)*t, ease: p.ease})
        }
        (Some((_,p)),_) | (_,Some((_,p))) => Some(*p),
        _ => None,
    }
}

#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Obj {
    pub name: String,
    pub mesh: Mesh,
    pub pose: Pose,
    pub keys: Keys,
    #[serde(default)]
    pub color: Option<[u8;3]>,
    #[serde(default)]
    pub tex: Option<Tex>,
    /// Emission strength; unset is 1.
    #[serde(default)]
    pub glow: Option<f32>,
    /// Ink outline width; unset is 1.5, zero draws none.
    #[serde(default)]
    pub ink: Option<f32>,
    /// A flat 2D card showing a graphic or movie clip.
    #[serde(default)]
    pub plane: bool,
    /// The part of the graphic the texture spans: x, y, width, height (unset: 256 square).
    #[serde(default)]
    pub rect: Option<[f32;4]>,
    /// soundD: the library sound this object emits.
    #[serde(default)]
    pub sound: Option<u64>,
    /// soundD volume, 0 to 1; unset is 1.
    #[serde(default)]
    pub volume: Option<f32>,
    /// soundD repeats for as long as its item is on the stage.
    #[serde(default)]
    pub looping: bool,
}

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub enum Tex {
    Bitmap(u64),
    Graphic(u64),
}

/// A library item: meshD (one object) or threeD (a scene with a camera).
#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Item {
    pub flat: bool,
    pub scene: Scene,
}

#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Scene {
    pub objs: Vec<Obj>,
    pub cam: Keys,
}
impl Scene {
    pub fn is_empty(&self) -> bool { self.objs.is_empty() && self.cam.is_empty() }
    /// The number of frames the keyframes span.
    pub fn length(&self) -> u32 {
        let last = self.objs.iter().map(|o| &o.keys).chain([&self.cam]).filter_map(|k| k.keys().next_back()).max();
        last.map_or(1,|&f| f.min(9_999)+1)
    }
    pub fn checked(mut self) -> Option<Self> {
        if self.objs.len()>64 { return None; }
        for o in &mut self.objs {
            o.mesh = std::mem::take(&mut o.mesh).checked()?;
        }
        Some(self)
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::*;
    #[test]
    fn emission_has_no_shading() {
        let obj = Obj{mesh: Mesh::cube(), color: Some([100,50,200]), glow: Some(2.0), ..Default::default()};
        let s = Scene{objs: vec![obj], ..Default::default()};
        let faces = s.project(0);
        assert_eq!(faces.len(),6);
        assert!(faces.iter().all(|f| f.rgb==[200,100,255]));
    }
    #[test]
    fn eased_keys_start_slowly() {
        let mut k = Keys::new();
        k.insert(0,Pose{ease: Some([0,0]), ..Pose::default()});
        k.insert(10,Pose{pos: [8.0,0.0,0.0], ..Pose::default()});
        assert_eq!(pose_at(&k,5).map(|p| p.pos[0]),Some(2.0));
        assert_eq!(pose_at(&k,10).map(|p| p.pos[0]),Some(8.0));
    }
    #[test]
    fn tween_halfway() {
        let mut k = Keys::new();
        k.insert(0,Pose::default());
        k.insert(10,Pose{pos: [10.0,0.0,0.0], ..Pose::default()});
        assert_eq!(pose_at(&k,5).map(|p| p.pos[0]),Some(5.0));
        assert_eq!(pose_at(&k,20).map(|p| p.pos[0]),Some(10.0));
    }
}
