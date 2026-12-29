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
}

#[derive(Clone,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Scene {
    pub objs: Vec<Obj>,
    pub cam: Keys,
}
impl Scene {
    pub fn is_empty(&self) -> bool { self.objs.is_empty() && self.cam.is_empty() }
    // faces in screen units (y down), far to near
    pub fn project(&self,f: u32) -> Vec<([u8;3],Vec<(f32,f32)>)> {
        let cam = pose_at(&self.cam,f).unwrap_or(Pose{rot: [25.0,30.0,0.0], ..Pose::default()});
        let (sp,cp) = cam.rot[0].to_radians().sin_cos();
        let (sy,cy) = cam.rot[1].to_radians().sin_cos();
        let mut faces = Vec::new();
        for o in &self.objs {
            let pose = pose_at(&o.keys,f).unwrap_or(o.pose);
            let pts: Vec<_> = o.mesh.verts.iter().map(|&v| {
                let [x,y,z] = pose.apply(v);
                let depth = z*cy-x*sy;
                (x*cy+z*sy,-(y*cp-depth*sp),y*sp+depth*cp)
            }).collect();
            for face in &o.mesh.faces {
                let d = face.iter().map(|&k| pts[k].2).sum::<f32>()/face.len() as f32;
                faces.push((d,o.color.unwrap_or(TOON),face.iter().map(|&k| (pts[k].0,pts[k].1)).collect::<Vec<_>>()));
            }
        }
        faces.sort_by(|a,b| a.0.total_cmp(&b.0));
        faces.into_iter().map(|p| (p.1,p.2)).collect()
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
    fn tween_halfway() {
        let mut k = Keys::new();
        k.insert(0,Pose::default());
        k.insert(10,Pose{pos: [10.0,0.0,0.0], ..Pose::default()});
        assert_eq!(pose_at(&k,5).map(|p| p.pos[0]),Some(5.0));
        assert_eq!(pose_at(&k,20).map(|p| p.pos[0]),Some(10.0));
    }
}
