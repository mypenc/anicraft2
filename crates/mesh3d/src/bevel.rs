//! Edge and vertex bevel for a closed or open polygon mesh.
use crate::{Mesh,V3};
use std::collections::{BTreeMap,BTreeSet};

fn edge(a: usize,b: usize) -> (usize,usize) { (a.min(b),a.max(b)) }

// a new point: slid from a vertex along an edge, or inset into one face's corner
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
enum At { Slide(usize,usize), Inset(usize,usize) }

impl Mesh {
    // bevels the edges whose two ends are selected
    pub fn bevel_edges(&mut self,amount: f32) {
        let mut edges = BTreeSet::new();
        for f in &self.faces {
            for k in 0..f.len() {
                let (a,b) = (f[k],f[(k+1)%f.len()]);
                if self.sel.get(a)==Some(&true) && self.sel.get(b)==Some(&true) { edges.insert(edge(a,b)); }
            }
        }
        let verts = edges.iter().flat_map(|&(a,b)| [a,b]).collect();
        self.bevel(&verts,&edges,amount);
    }
    // cuts each selected vertex off into a new face
    pub fn bevel_verts(&mut self,amount: f32) {
        let verts = (0..self.verts.len()).filter(|&i| self.sel.get(i)==Some(&true)).collect();
        self.bevel(&verts,&BTreeSet::new(),amount);
    }
    fn bevel(&mut self,cut: &BTreeSet<usize>,edges: &BTreeSet<(usize,usize)>,amount: f32) {
        if cut.is_empty() || !amount.is_finite() || amount<=0.0 || self.faces.len()+edges.len()+cut.len()>20_000 { return; }
        let old = self.verts.clone();
        // never slide past the middle of an edge
        let step = |from: usize,to: usize| -> V3 {
            let d = [0,1,2].map(|x| old[to][x]-old[from][x]);
            let len = d.iter().map(|c| c*c).sum::<f32>().sqrt().max(1e-6);
            let t = amount.min(len*0.45)/len;
            d.map(|c| c*t)
        };
        let mut made: BTreeMap<At,usize> = BTreeMap::new();
        let mut verts = old.clone();
        let mut point = |key: At,pos: V3| -> usize {
            *made.entry(key).or_insert_with(|| { verts.push(pos); verts.len()-1 })
        };
        let mut faces: Vec<Vec<usize>> = Vec::new();
        // per face: what each original corner turned into
        let mut corners: Vec<BTreeMap<usize,Vec<usize>>> = Vec::new();
        // boundary of each cap, as directed links between new points
        let mut caps: BTreeMap<usize,BTreeMap<usize,usize>> = BTreeMap::new();
        for (fi,f) in self.faces.iter().enumerate() {
            let n = f.len();
            let mut out = Vec::new();
            let mut map = BTreeMap::new();
            for k in 0..n {
                let (p,v,q) = (f[(k+n-1)%n],f[k],f[(k+1)%n]);
                let at = |to: usize| [0,1,2].map(|x| old[v][x]+step(v,to)[x]);
                let ids = if !cut.contains(&v) {
                    vec![v]
                } else {
                    match (edges.contains(&edge(p,v)),edges.contains(&edge(v,q))) {
                        (true,true) => {
                            let (a,b) = (step(v,p),step(v,q));
                            vec![point(At::Inset(fi,v),[0,1,2].map(|x| old[v][x]+a[x]+b[x]))]
                        }
                        (true,false) => vec![point(At::Slide(v,q),at(q))],
                        (false,true) => vec![point(At::Slide(v,p),at(p))],
                        (false,false) => vec![point(At::Slide(v,p),at(p)),point(At::Slide(v,q),at(q))],
                    }
                };
                if ids.len()==2 { caps.entry(v).or_default().insert(ids[1],ids[0]); }
                out.extend_from_slice(&ids);
                map.insert(v,ids);
            }
            faces.push(out);
            corners.push(map);
        }
        // the face on each side of a directed edge
        let mut side = BTreeMap::new();
        for (fi,f) in self.faces.iter().enumerate() {
            for k in 0..f.len() { side.insert((f[k],f[(k+1)%f.len()]),fi); }
        }
        for &(a,b) in edges {
            let (Some(&f),Some(&g)) = (side.get(&(a,b)),side.get(&(b,a))) else { continue };
            let pick = |face: usize,v: usize,last: bool| corners[face].get(&v).and_then(|c| if last { c.last() } else { c.first() }).copied();
            let (Some(fa),Some(fb),Some(ga),Some(gb)) = (pick(f,a,true),pick(f,b,false),pick(g,a,false),pick(g,b,true)) else { continue };
            let mut quad = vec![fb,fa,ga,gb];
            quad.dedup();
            if quad.first()==quad.last() { quad.pop(); }
            if quad.len()>2 { faces.push(quad); }
            if fa!=ga { caps.entry(a).or_default().insert(ga,fa); }
            if fb!=gb { caps.entry(b).or_default().insert(fb,gb); }
        }
        for links in caps.values() {
            let Some(&start) = links.keys().next() else { continue };
            let mut ring = vec![start];
            let mut at = start;
            while let Some(&next) = links.get(&at) {
                if next==start || ring.len()>=64 { break; }
                ring.push(next);
                at = next;
            }
            if ring.len()>2 { faces.push(ring); }
        }
        faces.retain(|f| f.len()<=64);
        // drop the verts that were replaced
        let mut map = vec![None;verts.len()];
        let mut kept = Vec::new();
        let mut sel = Vec::new();
        for f in &mut faces {
            for i in f {
                *i = *map[*i].get_or_insert_with(|| {
                    kept.push(verts[*i]);
                    sel.push(*i>=old.len());
                    kept.len()-1
                });
            }
        }
        self.verts = kept;
        self.faces = faces;
        self.sel = sel;
        self.uvs = Vec::new();
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::*;

    // every directed edge has exactly one opposite
    fn closed(m: &Mesh) -> bool {
        let mut seen = BTreeMap::new();
        for f in &m.faces {
            for k in 0..f.len() { *seen.entry((f[k],f[(k+1)%f.len()])).or_insert(0) += 1; }
        }
        seen.iter().all(|(&(a,b),&n)| n==1 && seen.get(&(b,a))==Some(&1))
    }
    #[test]
    fn bevel_every_edge_of_a_cube() {
        let mut m = Mesh::cube();
        m.sel.fill(true);
        m.bevel_edges(0.2);
        assert_eq!((m.verts.len(),m.faces.len()),(24,26));
        assert!(closed(&m));
    }
    #[test]
    fn bevel_one_edge() {
        let mut m = Mesh::cube();
        m.select(&[0,1]);
        m.bevel_edges(0.2);
        assert!(closed(&m));
        assert_eq!(m.faces.len(),7);
    }
    #[test]
    fn bevel_one_vert() {
        let mut m = Mesh::cube();
        m.select(&[7]);
        m.bevel_verts(0.5);
        assert_eq!((m.verts.len(),m.faces.len()),(10,7));
        assert!(closed(&m));
    }
}
