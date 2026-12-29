mod bevel;
mod ops;
pub mod render;
pub mod scene;

pub type V3 = [f32;3];

#[derive(Clone,Debug,Default,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub faces: Vec<Vec<usize>>,
    /// Per face, per corner texture coordinates; missing ones are projected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uvs: Vec<Vec<[f32;2]>>,
    #[serde(skip)]
    pub sel: Vec<bool>,
}

impl Mesh {
    pub fn cube() -> Self {
        let verts = (0..8).map(|i| [0,1,2].map(|a| if i>>a&1==1 {1.0} else {-1.0})).collect();
        let faces = [[0,4,6,2],[1,3,7,5],[0,1,5,4],[2,6,7,3],[0,2,3,1],[4,5,7,6]];
        Self{verts, faces: faces.iter().map(|f| f.to_vec()).collect(), sel: vec![false;8], uvs: Vec::new()}
    }
    // rejects untrusted data that would break editing, and rebuilds the selection
    pub fn checked(mut self) -> Option<Self> {
        let n = self.verts.len();
        if n>20_000 || self.faces.len()>20_000 { return None; }
        if self.faces.iter().any(|f| f.len()<3 || f.len()>64 || f.iter().any(|&i| i>=n)) { return None; }
        if self.verts.iter().flatten().any(|c| !c.is_finite()) { return None; }
        if self.uvs.len()>self.faces.len() || self.uvs.iter().any(|u| u.len()>64) || self.uvs.iter().flatten().flatten().any(|c| !c.is_finite()) { return None; }
        self.sel = vec![false;n];
        Some(self)
    }
    // an upright card facing +z, its artwork the right way up
    pub fn quad(w: f32,h: f32) -> Self {
        let (x,y) = (w/2.0,h/2.0);
        let mut m = Self::new(vec![[-x,y,0.0],[-x,-y,0.0],[x,-y,0.0],[x,y,0.0]],vec![vec![0,1,2,3]]);
        m.uvs = vec![vec![[0.0,0.0],[0.0,1.0],[1.0,1.0],[1.0,0.0]]];
        m
    }
    fn new(verts: Vec<V3>,faces: Vec<Vec<usize>>) -> Self {
        let sel = vec![false;verts.len()];
        Self{verts,faces,sel,uvs: Vec::new()}
    }
    // rings of (radius,height) joined into quads around Y
    fn lathe(rings: &[(f32,f32)]) -> Self {
        let n = 16;
        let verts = rings.iter().flat_map(|&(r,y)| (0..n).map(move |i| {
            let (s,c) = (i as f32/n as f32*std::f32::consts::TAU).sin_cos();
            [c*r,y,s*r]
        })).collect();
        let faces = (1..rings.len()).flat_map(|j| (0..n).map(move |i| {
            let (a,b) = ((j-1)*n,j*n);
            vec![a+i,a+(i+1)%n,b+(i+1)%n,b+i]
        })).collect();
        Self::new(verts,faces)
    }
    pub fn sphere() -> Self {
        Self::lathe(&(0..=8).map(|j| (j as f32/8.0*std::f32::consts::PI).sin_cos()).map(|(s,c)| (s.max(0.001),-c)).collect::<Vec<_>>())
    }
    pub fn cone() -> Self { Self::lathe(&[(0.001,-1.0),(1.0,-1.0),(0.001,1.0)]) }
    pub fn cylinder() -> Self { Self::lathe(&[(0.001,-1.0),(1.0,-1.0),(1.0,1.0),(0.001,1.0)]) }
    pub fn from_obj(text: &str) -> Option<Self> {
        let (mut verts,mut faces,mut vt,mut uvs) = (Vec::new(),Vec::new(),Vec::<[f32;2]>::new(),Vec::new());
        for line in text.lines() {
            let mut w = line.split_whitespace();
            match w.next() {
                Some("v") => {
                    let c: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                    verts.push(<V3>::try_from(c).ok()?);
                }
                Some("vt") => {
                    let c: Vec<f32> = w.take(2).filter_map(|x| x.parse().ok()).collect();
                    vt.push([c.first().copied()?,1.0-c.get(1).copied().unwrap_or(0.0)]);
                }
                Some("f") => {
                    let (mut face,mut uv) = (Vec::new(),Vec::new());
                    for x in w {
                        let mut part = x.split('/');
                        face.push(part.next()?.parse::<usize>().ok()?.checked_sub(1)?);
                        if let Some(t) = part.next().and_then(|t| t.parse::<usize>().ok()).and_then(|t| vt.get(t.checked_sub(1)?)) { uv.push(*t); }
                    }
                    faces.push(face);
                    uvs.push(uv);
                }
                _ => {}
            }
        }
        let mut m = Self::new(verts,faces);
        if !vt.is_empty() { m.uvs = uvs; }
        m.checked()
    }
    pub fn to_obj(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for v in &self.verts { let _ = writeln!(out,"v {} {} {}",v[0],v[1],v[2]); }
        let mut at = 1;
        for (i,f) in self.faces.iter().enumerate() {
            for uv in self.face_uv(i) { let _ = writeln!(out,"vt {} {}",uv[0],1.0-uv[1]); }
            out.push('f');
            for (k,v) in f.iter().enumerate() { let _ = write!(out," {}/{}",v+1,at+k); }
            out.push('\n');
            at += f.len();
        }
        out
    }
    // stored coordinates when they fit the face, else a flat projection along its main axis
    pub fn face_uv(&self,i: usize) -> Vec<[f32;2]> {
        let Some(f) = self.faces.get(i) else { return Vec::new() };
        if let Some(u) = self.uvs.get(i).filter(|u| u.len()==f.len()) { return u.clone(); }
        let p: Vec<V3> = f.iter().map(|&k| self.verts.get(k).copied().unwrap_or_default()).collect();
        let mut n = [0.0f32;3];
        for k in 0..p.len() {
            let (a,b) = (p[k],p[(k+1)%p.len()]);
            for x in 0..3 {
                let (y,z) = ((x+1)%3,(x+2)%3);
                n[x] += (a[y]-b[y])*(a[z]+b[z]);
            }
        }
        let axis = (0..3).max_by(|&a,&b| n[a].abs().total_cmp(&n[b].abs())).unwrap_or(2);
        let (u,v) = match axis { 0 => (2,1), 1 => (0,2), _ => (0,1) };
        p.iter().map(|q| [(q[u]+1.0)/2.0,(1.0-q[v])/2.0]).collect()
    }
    fn full(&self,f: &[usize]) -> bool { f.iter().all(|&i| self.sel[i]) }
    // pulls the fully selected faces out by dist along their average normal
    pub fn extrude(&mut self,dist: f32) {
        let picked: Vec<usize> = (0..self.faces.len()).filter(|&i| self.full(&self.faces[i])).collect();
        if picked.is_empty() { return; }
        let mut nrm = [0.0f32;3];
        let mut edges = Vec::new();
        for &fi in &picked {
            let f = &self.faces[fi];
            for k in 0..f.len() {
                let (a,b) = (f[k],f[(k+1)%f.len()]);
                edges.push((a,b));
                let (p,q) = (self.verts[a],self.verts[b]);
                for x in 0..3 {
                    let (y,z) = ((x+1)%3,(x+2)%3);
                    nrm[x] += (p[y]-q[y])*(p[z]+q[z]);
                }
            }
        }
        let len = nrm.iter().map(|c| c*c).sum::<f32>().sqrt().max(1e-6);
        let mut map = std::collections::BTreeMap::new();
        for &(a,_) in &edges {
            map.entry(a).or_insert_with(|| {
                let v = self.verts[a];
                self.verts.push([0,1,2].map(|x| v[x]+nrm[x]/len*dist));
                self.sel.push(true);
                self.verts.len()-1
            });
        }
        for &fi in &picked {
            for i in &mut self.faces[fi] { *i = map.get(i).copied().unwrap_or(*i); }
        }
        for &(a,b) in edges.iter().filter(|&&(a,b)| !edges.contains(&(b,a))) {
            if let (Some(&c),Some(&d)) = (map.get(&a),map.get(&b)) { self.faces.push(vec![a,b,d,c]); }
        }
        map.keys().for_each(|&i| self.sel[i]=false);
    }
    // removes fully selected faces and any vert left unused
    pub fn delete(&mut self) {
        let sel = self.sel.clone();
        let keep: Vec<bool> = self.faces.iter().map(|f| !f.iter().all(|&i| sel[i])).collect();
        let mut uvs = std::mem::take(&mut self.uvs);
        uvs.resize(keep.len(),Vec::new());
        let uvs = uvs.into_iter().zip(&keep).filter(|p| *p.1).map(|p| p.0).collect();
        let mut at = keep.iter();
        self.faces.retain(|_| at.next()==Some(&true));
        let mut map = vec![None;self.verts.len()];
        let mut verts = Vec::new();
        for f in &mut self.faces {
            for i in f {
                *i = *map[*i].get_or_insert_with(|| {
                    verts.push(self.verts[*i]);
                    verts.len()-1
                });
            }
        }
        *self = Self::new(verts,std::mem::take(&mut self.faces));
        self.uvs = uvs;
    }
    pub fn rotate(&mut self,axis: V3,angle: f32) {
        let n = self.sel.iter().filter(|s| **s).count();
        if n==0 { return; }
        let mut mid = [0.0;3];
        for (v,_) in self.verts.iter().zip(&self.sel).filter(|p| *p.1) {
            for a in 0..3 { mid[a] += v[a]/n as f32; }
        }
        let (s,c) = angle.sin_cos();
        let k = axis;
        for (v,_) in self.verts.iter_mut().zip(&self.sel).filter(|p| *p.1) {
            let p = [0,1,2].map(|a| v[a]-mid[a]);
            let d: f32 = (0..3).map(|a| k[a]*p[a]).sum();
            *v = [0,1,2].map(|a| {
                let (y,z) = ((a+1)%3,(a+2)%3);
                mid[a]+p[a]*c+(k[y]*p[z]-k[z]*p[y])*s+k[a]*d*(1.0-c)
            });
        }
    }
    pub fn select(&mut self,ids: &[usize]) {
        for &i in ids {
            if let Some(s) = self.sel.get_mut(i) { *s=true; }
        }
    }
    pub fn grow(&mut self) {
        let old = self.sel.clone();
        for f in &self.faces {
            if f.iter().any(|&i| old[i]) { f.iter().for_each(|&i| self.sel[i]=true); }
        }
    }
    pub fn shrink(&mut self) {
        let old = self.sel.clone();
        for f in &self.faces {
            if f.iter().any(|&i| !old[i]) { f.iter().for_each(|&i| self.sel[i]=false); }
        }
    }
    // 1 for selected, smooth falloff within radius (proportional editing), else 0
    fn weights(&self,radius: f32) -> Vec<f32> {
        let picked: Vec<V3> = self.verts.iter().zip(&self.sel).filter(|p| *p.1).map(|p| *p.0).collect();
        self.verts.iter().zip(&self.sel).map(|(v,&s)| {
            if s { return 1.0; }
            if radius<=0.0 { return 0.0; }
            let near = picked.iter().map(|p| (0..3).map(|a| (v[a]-p[a]).powi(2)).sum::<f32>().sqrt()).fold(f32::MAX,f32::min);
            let t = (1.0-near/radius).max(0.0);
            t*t*(3.0-2.0*t)
        }).collect()
    }
    pub fn grab(&mut self,delta: V3,radius: f32) {
        let w = self.weights(radius);
        for (v,w) in self.verts.iter_mut().zip(w) {
            for a in 0..3 { v[a] += delta[a]*w; }
        }
    }
    pub fn scale(&mut self,by: V3,radius: f32) {
        let n = self.sel.iter().filter(|s| **s).count();
        if n==0 { return; }
        let mut mid = [0.0;3];
        for (v,_) in self.verts.iter().zip(&self.sel).filter(|p| *p.1) {
            for a in 0..3 { mid[a] += v[a]/n as f32; }
        }
        let w = self.weights(radius);
        for (v,w) in self.verts.iter_mut().zip(w) {
            for a in 0..3 { v[a] += (v[a]-mid[a])*(by[a]-1.0)*w; }
        }
    }
    // adds a reflected copy across one axis (0=x), welding verts on the plane
    pub fn mirror(&mut self,axis: usize) {
        if axis>2 { return; }
        let mut map = Vec::with_capacity(self.verts.len());
        for i in 0..self.verts.len() {
            let mut v = self.verts[i];
            if v[axis].abs()<1e-5 {
                map.push(i);
                continue;
            }
            v[axis] = -v[axis];
            map.push(self.verts.len());
            self.verts.push(v);
            self.sel.push(self.sel[i]);
        }
        let copies: Vec<Vec<usize>> = self.faces.iter().filter(|f| f.iter().any(|&i| map[i]!=i))
            .map(|f| f.iter().rev().map(|&i| map[i]).collect()).collect();
        self.faces.extend(copies);
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::*;

    #[test]
    fn select_grow_shrink() {
        let mut m = Mesh::cube();
        m.select(&[0,99]);
        m.grow();
        assert_eq!(m.sel.iter().filter(|s| **s).count(),7);
        m.shrink();
        assert!(m.sel[0] && !m.sel[7]);
    }
    #[test]
    fn grab_falloff() {
        let mut m = Mesh::cube();
        m.select(&[0]);
        m.grab([0.0,0.0,-1.0],3.0);
        assert_eq!(m.verts[0][2],-2.0);
        assert!(m.verts[1][2]< -1.0);
        assert_eq!(m.verts[7][2],1.0);
    }
    #[test]
    fn extrude_delete_obj() {
        let mut m = Mesh::cube();
        m.select(&[0,4,6,2]);
        m.extrude(1.0);
        assert_eq!((m.verts.len(),m.faces.len()),(12,10));
        m.delete();
        assert_eq!(m.faces.len(),9);
        assert!(Mesh::from_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3").is_some());
        assert!(Mesh::from_obj("f 0 1 2").is_none());
    }
    #[test]
    fn mirror_copies() {
        let mut m = Mesh::cube();
        m.mirror(0);
        assert_eq!((m.verts.len(),m.faces.len()),(16,12));
    }
}
