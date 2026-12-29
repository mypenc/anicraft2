//! Scene → screen polygons: perspective, exact back-to-front order (BSP), textured pieces.
use crate::scene::{Pose,Scene,Tex,TOON,pose_at};
use crate::V3;

/// The eye's distance from the centre of view, in scene units.
pub const EYE: f32 = 8.0;
const NEAR: f32 = EYE-0.5;
const MAX_POLYS: usize = 4_000;

/// A textured triangle of a face.
pub struct Tri {
    pub pts: [(f32,f32);3],
    pub uv: [[f32;2];3],
}

pub struct Face {
    pub obj: usize,
    pub rgb: [u8;3],
    pub pts: Vec<(f32,f32)>,
    /// Whether the side from each point to the next gets ink (not where a face was split).
    pub edges: Vec<bool>,
    pub tex: Option<Tex>,
    pub tris: Vec<Tri>,
    /// The part of a graphic the texture coordinates span: x, y, width, height.
    pub rect: [f32;4],
    /// A flat 2D card: no fill and no ink, only its artwork.
    pub plane: bool,
    pub glow: f32,
    pub ink: f32,
}

#[derive(Clone)]
struct Corner { p: V3, uv: [f32;2], edge: bool }

#[derive(Clone)]
struct Poly { c: Vec<Corner>, id: usize, obj: usize }

fn lerp(a: &Corner,b: &Corner,t: f32) -> Corner {
    Corner{
        p: [0,1,2].map(|i| a.p[i]+(b.p[i]-a.p[i])*t),
        uv: [0,1].map(|i| a.uv[i]+(b.uv[i]-a.uv[i])*t),
        edge: a.edge,
    }
}

fn dot(a: V3,b: V3) -> f32 { a[0]*b[0]+a[1]*b[1]+a[2]*b[2] }

fn plane_of(c: &[Corner]) -> Option<(V3,f32)> {
    let mut n = [0.0f32;3];
    for k in 0..c.len() {
        let (a,b) = (c[k].p,c[(k+1)%c.len()].p);
        for x in 0..3 {
            let (y,z) = ((x+1)%3,(x+2)%3);
            n[x] += (a[y]-b[y])*(a[z]+b[z]);
        }
    }
    let len = dot(n,n).sqrt();
    if len<1e-6 || !len.is_finite() { return None; }
    let n = n.map(|v| v/len);
    Some((n,dot(n,c[0].p)))
}

// the two sides of a polygon cut by a plane; the cut itself gets no ink
fn split(c: &[Corner],n: V3,w: f32) -> (Vec<Corner>,Vec<Corner>) {
    let (mut front,mut back) = (Vec::new(),Vec::new());
    for k in 0..c.len() {
        let (a,b) = (&c[k],&c[(k+1)%c.len()]);
        let (da,db) = (dot(n,a.p)-w,dot(n,b.p)-w);
        if da>=-1e-4 { front.push(a.clone()); }
        if da<=1e-4 { back.push(a.clone()); }
        if (da>1e-4 && db < -1e-4) || (da < -1e-4 && db>1e-4) {
            let cut = lerp(a,b,da/(da-db));
            // leaving a side, the next edge of that side runs along the cut
            let (mut on_front,mut on_back) = (cut.clone(),cut);
            if da>0.0 { on_front.edge = false; } else { on_back.edge = false; }
            front.push(on_front);
            back.push(on_back);
        } else if da.abs()<=1e-4 {
            if db < -1e-4 && let Some(l) = front.last_mut() { l.edge = false; }
            if db>1e-4 && let Some(l) = back.last_mut() { l.edge = false; }
        }
    }
    (front,back)
}

enum Task { Sort(Vec<Poly>), Emit(Vec<Poly>) }

// back to front as seen from (0,0,EYE)
fn order(polys: Vec<Poly>) -> Vec<Poly> {
    let mut todo = vec![Task::Sort(polys)];
    let mut out = Vec::new();
    let mut made = 0usize;
    while let Some(task) = todo.pop() {
        let mut list = match task {
            Task::Emit(l) => { out.extend(l); continue; }
            Task::Sort(l) => l,
        };
        if list.is_empty() { continue; }
        let pick = list.len()/2;
        let Some((n,w)) = plane_of(&list[pick].c) else {
            list.remove(pick);
            todo.push(Task::Sort(list));
            continue;
        };
        let (mut front,mut back,mut on) = (Vec::new(),Vec::new(),Vec::new());
        for (i,poly) in list.into_iter().enumerate() {
            let d: Vec<f32> = poly.c.iter().map(|c| dot(n,c.p)-w).collect();
            if i==pick || d.iter().all(|d| d.abs()<=1e-4) { on.push(poly); }
            else if d.iter().all(|&d| d>=-1e-4) { front.push(poly); }
            else if d.iter().all(|&d| d<=1e-4) { back.push(poly); }
            else if made<MAX_POLYS {
                made += 1;
                let (f,b) = split(&poly.c,n,w);
                if f.len()>2 { front.push(Poly{c: f, ..poly.clone()}); }
                if b.len()>2 { back.push(Poly{c: b, ..poly}); }
            } else {
                front.push(poly);
            }
        }
        // coplanar faces keep object order, so a later card lies on an earlier one
        on.sort_by_key(|p| p.id);
        let (far,near) = if n[2]*EYE-w>0.0 { (back,front) } else { (front,back) };
        todo.push(Task::Sort(near));
        todo.push(Task::Emit(on));
        todo.push(Task::Sort(far));
    }
    out
}

/// A world point as the camera has it: x right, y up, z towards the eye.
pub fn camera_space(cam: &Pose,world: V3) -> V3 {
    let (sp,cp) = cam.rot[0].to_radians().sin_cos();
    let (sy,cy) = cam.rot[1].to_radians().sin_cos();
    let (sr,cr) = cam.rot[2].to_radians().sin_cos();
    // the camera looks at its position
    let [x,y,z] = [world[0]-cam.pos[0],world[1]-cam.pos[1],world[2]-cam.pos[2]];
    let depth = z*cy-x*sy;
    let (x,y,z) = (x*cy+z*sy,y*cp-depth*sp,y*sp+depth*cp);
    [x*cr-y*sr,x*sr+y*cr,z]
}

/// Perspective scale at a camera space depth (larger is nearer).
pub fn lens(depth: f32) -> f32 { EYE/(EYE-depth.min(NEAR)) }

fn screen(p: V3) -> (f32,f32) {
    let k = lens(p[2]);
    (p[0]*k,-p[1]*k)
}

impl Scene {
    // faces in screen units (y down), far to near
    pub fn project(&self,f: u32) -> Vec<Face> {
        let cam = pose_at(&self.cam,f).unwrap_or(Pose{rot: [25.0,30.0,0.0], ..Pose::default()});
        let mut polys = Vec::new();
        for (oi,o) in self.objs.iter().enumerate() {
            let pose = pose_at(&o.keys,f).unwrap_or(o.pose);
            let pts: Vec<V3> = o.mesh.verts.iter().map(|&v| camera_space(&cam,pose.apply(v))).collect();
            for (i,face) in o.mesh.faces.iter().enumerate() {
                let uv = o.mesh.face_uv(i);
                let Some(c) = face.iter().zip(&uv).map(|(&k,&uv)| pts.get(k).map(|&p| Corner{p,uv,edge: true})).collect::<Option<Vec<_>>>() else { continue };
                // clip what is at or behind the eye
                let c = if c.iter().any(|c| c.p[2]>NEAR) { split(&c,[0.0,0.0,1.0],NEAR).1 } else { c };
                if c.len()<3 || plane_of(&c).is_none() { continue; }
                polys.push(Poly{c,id: polys.len(),obj: oi});
            }
        }
        order(polys).into_iter().filter_map(|poly| self.face(poly)).collect()
    }
    fn face(&self,poly: Poly) -> Option<Face> {
        let o = self.objs.get(poly.obj)?;
        let glow = o.glow.unwrap_or(1.0).clamp(0.0,4.0);
        // toon emission: the colour is emitted as is, so no light or shadow touches it
        let rgb = o.color.unwrap_or(TOON).map(|c| (f32::from(c)*glow).min(255.0) as u8);
        let mut tris = Vec::new();
        if o.tex.is_some() {
            let k: Vec<f32> = poly.c.iter().map(|c| lens(c.p[2])).collect();
            let ratio = k.iter().copied().fold(0.0,f32::max)/k.iter().copied().fold(f32::MAX,f32::min);
            // pieces small enough that a flat mapping can't be told from perspective
            let n = if ratio<1.02 { 1 } else { ((ratio-1.0)*10.0).ceil().clamp(2.0,6.0) as usize };
            for t in 1..poly.c.len()-1 {
                let (a,b,c) = (&poly.c[0],&poly.c[t],&poly.c[t+1]);
                let at = |i: usize,j: usize| lerp(&lerp(a,b,i as f32/n as f32),&lerp(a,c,i as f32/n as f32),if i==0 { 0.0 } else { j as f32/i as f32 });
                for i in 0..n {
                    for j in 0..=i {
                        let mut add = |v: [Corner;3]| tris.push(Tri{pts: [screen(v[0].p),screen(v[1].p),screen(v[2].p)], uv: [v[0].uv,v[1].uv,v[2].uv]});
                        add([at(i,j),at(i+1,j),at(i+1,j+1)]);
                        if j<i { add([at(i,j),at(i+1,j+1),at(i,j+1)]); }
                    }
                }
            }
        }
        Some(Face{
            obj: poly.obj,
            rgb,
            pts: poly.c.iter().map(|c| screen(c.p)).collect(),
            edges: poly.c.iter().map(|c| c.edge).collect(),
            tex: o.tex,
            tris,
            rect: o.rect.unwrap_or([0.0,0.0,256.0,256.0]),
            plane: o.plane,
            glow,
            ink: o.ink.unwrap_or(1.5).clamp(0.0,16.0),
        })
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::*;
    use crate::{Mesh,scene::Obj};

    #[test]
    fn crossing_cards_are_split_and_near_things_are_bigger() {
        let card = |rot: f32| Obj{mesh: Mesh::quad(1.0,1.0), pose: Pose{rot: [0.0,rot,0.0], ..Pose::default()}, ..Default::default()};
        let mut s = Scene{objs: vec![card(45.0),card(-45.0)], ..Default::default()};
        s.cam.insert(0,Pose::default());
        assert!(s.project(0).len()>2);
        assert!(lens(1.0)>1.0 && lens(-1.0)<1.0);
    }
}
