//! Edge loops, loop cuts and merging.
use crate::{Mesh,V3};
use std::collections::{BTreeMap,BTreeSet};

type Edge = (usize,usize);
fn edge(a: usize,b: usize) -> Edge { (a.min(b),a.max(b)) }

impl Mesh {
    fn edge_faces(&self) -> BTreeMap<Edge,Vec<usize>> {
        let mut map: BTreeMap<Edge,Vec<usize>> = BTreeMap::new();
        for (fi,f) in self.faces.iter().enumerate() {
            for k in 0..f.len() { map.entry(edge(f[k],f[(k+1)%f.len()])).or_default().push(fi); }
        }
        map
    }
    // the edges that run on straight through the ends of (a,b)
    pub fn edge_loop(&self,a: usize,b: usize) -> Vec<Edge> {
        let faces = self.edge_faces();
        if !faces.contains_key(&edge(a,b)) { return Vec::new(); }
        let mut found = BTreeSet::from([edge(a,b)]);
        for (mut from,mut at) in [(a,b),(b,a)] {
            loop {
                let here = &faces[&edge(from,at)];
                let around: Vec<Edge> = faces.keys().filter(|e| e.0==at || e.1==at).copied().collect();
                if around.len()!=4 { break; }
                // the one edge sharing no face with the edge we came by
                let mut next = around.iter().filter(|&&e| e!=edge(from,at) && faces[&e].iter().all(|f| !here.contains(f)));
                let (Some(&e),None) = (next.next(),next.next()) else { break };
                if !found.insert(e) { break; }
                from = at;
                at = if e.0==at { e.1 } else { e.0 };
            }
        }
        found.into_iter().collect()
    }
    // the edges a loop cut through (a,b) would split: opposite edges of each quad in the strip
    pub fn edge_ring(&self,a: usize,b: usize) -> Vec<Edge> {
        let faces = self.edge_faces();
        if !faces.contains_key(&edge(a,b)) { return Vec::new(); }
        let mut found = BTreeSet::from([edge(a,b)]);
        let mut todo = vec![edge(a,b)];
        while let Some(e) = todo.pop() {
            for &fi in faces.get(&e).into_iter().flatten() {
                let f = &self.faces[fi];
                if f.len()!=4 { continue; }
                let Some(k) = (0..4).find(|&k| edge(f[k],f[(k+1)%4])==e) else { continue };
                let other = edge(f[(k+2)%4],f[(k+3)%4]);
                if found.insert(other) { todo.push(other); }
            }
        }
        found.into_iter().collect()
    }
    // cuts a new loop through the middle of the ring at (a,b) and selects it
    pub fn loop_cut(&mut self,a: usize,b: usize) {
        let ring = self.edge_ring(a,b);
        if ring.is_empty() || self.verts.len()+ring.len()>20_000 || self.faces.len()+ring.len()>20_000 { return; }
        let mut mid = BTreeMap::new();
        for &(p,q) in &ring {
            let (u,v) = (self.verts[p],self.verts[q]);
            mid.insert((p,q),self.verts.len());
            self.verts.push([0,1,2].map(|x| (u[x]+v[x])/2.0));
        }
        let mut faces = Vec::new();
        for f in &self.faces {
            let mut out = Vec::new();
            let mut cuts = Vec::new();
            for k in 0..f.len() {
                out.push(f[k]);
                if let Some(&m) = mid.get(&edge(f[k],f[(k+1)%f.len()])) {
                    cuts.push(out.len());
                    out.push(m);
                }
            }
            match cuts[..] {
                [i,j] if f.len()==4 && j-i==3 => {
                    faces.push(out[i..=j].to_vec());
                    faces.push(out[j..].iter().chain(&out[..=i]).copied().collect());
                }
                _ => faces.push(out),
            }
        }
        self.faces = faces;
        self.uvs = Vec::new();
        self.sel = vec![false;self.verts.len()];
        mid.values().for_each(|&m| self.sel[m]=true);
    }
    // rewrites every vertex through `to`, dropping what collapses
    fn weld(&mut self,to: &[usize]) {
        let mut map = vec![None;self.verts.len()];
        let mut verts: Vec<V3> = Vec::new();
        let mut sel = Vec::new();
        let mut faces = Vec::new();
        for f in &self.faces {
            let mut out: Vec<usize> = f.iter().map(|&i| to[i]).collect();
            out.dedup();
            while out.len()>1 && out.first()==out.last() { out.pop(); }
            if out.len()<3 { continue; }
            for i in &mut out {
                *i = *map[*i].get_or_insert_with(|| {
                    verts.push(self.verts[*i]);
                    sel.push(self.sel.get(*i)==Some(&true));
                    verts.len()-1
                });
            }
            faces.push(out);
        }
        (self.verts,self.faces,self.sel,self.uvs) = (verts,faces,sel,Vec::new());
    }
    // all selected vertices become one, at their middle
    pub fn merge_selected(&mut self) {
        let picked: Vec<usize> = (0..self.verts.len()).filter(|&i| self.sel.get(i)==Some(&true)).collect();
        if picked.len()<2 { return; }
        let mid = [0,1,2].map(|x| picked.iter().map(|&i| self.verts[i][x]).sum::<f32>()/picked.len() as f32);
        self.verts[picked[0]] = mid;
        let to: Vec<usize> = (0..self.verts.len()).map(|i| if picked.contains(&i) { picked[0] } else { i }).collect();
        self.weld(&to);
    }
    // welds selected vertices onto any vertex closer than `distance`
    pub fn merge_by_distance(&mut self,distance: f32) {
        let mut to: Vec<usize> = (0..self.verts.len()).collect();
        for i in 0..self.verts.len() {
            if self.sel.get(i)!=Some(&true) { continue; }
            let near = (0..self.verts.len()).find(|&j| j!=i && to[j]==j
                && (0..3).map(|x| (self.verts[i][x]-self.verts[j][x]).powi(2)).sum::<f32>()<=distance*distance);
            if let Some(j) = near { to[i] = j; }
        }
        self.weld(&to);
    }
}

#[cfg(test)]
mod mesh_tests {
    use super::*;

    #[test]
    fn loop_cut_a_cube_then_select_the_loop() {
        let mut m = Mesh::cube();
        m.loop_cut(0,1);
        assert_eq!((m.verts.len(),m.faces.len()),(12,10));
        assert!(m.faces.iter().all(|f| f.len()==4));
        let a = m.sel.iter().position(|s| *s).unwrap_or(0);
        let ring = m.faces.iter().find_map(|f| (0..4).map(|k| (f[k],f[(k+1)%4])).find(|&(p,q)| p==a && m.sel[q]));
        assert_eq!(ring.map(|(p,q)| m.edge_loop(p,q).len()),Some(4));
    }
    #[test]
    fn merging() {
        let mut m = Mesh::cube();
        m.select(&[0,1]);
        m.merge_selected();
        assert_eq!((m.verts.len(),m.faces.len()),(7,6));
        let mut m = Mesh::cube();
        m.verts[1] = m.verts[0];
        m.sel.fill(true);
        m.merge_by_distance(0.001);
        assert_eq!(m.verts.len(),7);
    }
}
