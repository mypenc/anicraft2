use crate::{Mesh,V3};
use serde::{Serialize,Deserialize};

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct Pose {
    pub pos: V3,
    pub rot: V3,
    pub scale: f32,
}
impl Default for Pose {
    fn default() -> Self { Self{pos: [0.0;3], rot: [0.0;3], scale: 1.0} }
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

// linear tween between the keys around a frame, held outside them
pub fn pose_at(keys: &Keys,f: u32) -> Option<Pose> {
    let prev = keys.range(..=f).next_back();
    let next = keys.range(f..).next();
    match (prev,next) {
        (Some((&a,p)),Some((&b,q))) if a!=b => {
            let t = (f-a) as f32/(b-a) as f32;
            let mix = |x: V3,y: V3| [0,1,2].map(|i| x[i]+(y[i]-x[i])*t);
            Some(Pose{pos: mix(p.pos,q.pos), rot: mix(p.rot,q.rot), scale: p.scale+(q.scale-p.scale)*t})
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
}

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub enum Tex {
    Bitmap(u64),
    Graphic(u64),
}

pub struct Face {
    pub rgb: [u8;3],
    pub pts: Vec<(f32,f32)>,
    pub uv: Vec<[f32;2]>,
    pub tex: Option<Tex>,
    pub glow: f32,
    pub ink: f32,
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
    // faces in screen units (y down), far to near
    pub fn project(&self,f: u32) -> Vec<Face> {
        let cam = pose_at(&self.cam,f).unwrap_or(Pose{rot: [25.0,30.0,0.0], ..Pose::default()});
        let (sp,cp) = cam.rot[0].to_radians().sin_cos();
        let (sy,cy) = cam.rot[1].to_radians().sin_cos();
        let mut faces = Vec::new();
        for o in &self.objs {
            let pose = pose_at(&o.keys,f).unwrap_or(o.pose);
            let glow = o.glow.unwrap_or(1.0).clamp(0.0,4.0);
            // toon emission: the colour is emitted as is, so no light or shadow touches it
            let rgb = o.color.unwrap_or(TOON).map(|c| (f32::from(c)*glow).min(255.0) as u8);
            let ink = o.ink.unwrap_or(1.5).clamp(0.0,16.0);
            let pts: Vec<_> = o.mesh.verts.iter().map(|&v| {
                let [x,y,z] = pose.apply(v);
                let depth = z*cy-x*sy;
                (x*cy+z*sy,-(y*cp-depth*sp),y*sp+depth*cp)
            }).collect();
            for (i,face) in o.mesh.faces.iter().enumerate() {
                let Some(p) = face.iter().map(|&k| pts.get(k).copied()).collect::<Option<Vec<_>>>() else { continue };
                if p.is_empty() { continue; }
                let d = p.iter().map(|q| q.2).sum::<f32>()/p.len() as f32;
                faces.push((d,Face{rgb, pts: p.iter().map(|q| (q.0,q.1)).collect(), uv: o.mesh.face_uv(i), tex: o.tex, glow, ink}));
            }
        }
        faces.sort_by(|a,b| a.0.total_cmp(&b.0));
        faces.into_iter().map(|p| p.1).collect()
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
    fn tween_halfway() {
        let mut k = Keys::new();
        k.insert(0,Pose::default());
        k.insert(10,Pose{pos: [10.0,0.0,0.0], ..Pose::default()});
        assert_eq!(pose_at(&k,5).map(|p| p.pos[0]),Some(5.0));
        assert_eq!(pose_at(&k,20).map(|p| p.pos[0]),Some(10.0));
    }
}
