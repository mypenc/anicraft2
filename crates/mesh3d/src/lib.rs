pub type V3 = [f32;3];

#[derive(Clone,Debug,Default,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub faces: Vec<Vec<usize>>,
    #[serde(skip)]
    pub sel: Vec<bool>,
}

impl Mesh {
    pub fn cube() -> Self {
        let verts = (0..8).map(|i| [0,1,2].map(|a| if i>>a&1==1 {1.0} else {-1.0})).collect();
        let faces = [[0,4,6,2],[1,3,7,5],[0,1,5,4],[2,6,7,3],[0,2,3,1],[4,5,7,6]];
        Self{verts, faces: faces.iter().map(|f| f.to_vec()).collect(), sel: vec![false;8]}
    }
    // rejects untrusted data that would break editing, and rebuilds the selection
    pub fn checked(mut self) -> Option<Self> {
        let n = self.verts.len();
        if n>20_000 || self.faces.len()>20_000 { return None; }
        if self.faces.iter().any(|f| f.len()<3 || f.len()>64 || f.iter().any(|&i| i>=n)) { return None; }
        if self.verts.iter().flatten().any(|c| !c.is_finite()) { return None; }
        self.sel = vec![false;n];
        Some(self)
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
mod tests {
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
    fn mirror_copies() {
        let mut m = Mesh::cube();
        m.mirror(0);
        assert_eq!((m.verts.len(),m.faces.len()),(16,12));
    }
}
