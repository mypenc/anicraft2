//! 3D model files: glTF / GLB and FBX in, GLB out (through craft-mesh).
use crate::{EngineError,Result};
use anicraft_mesh3d::{Mesh,V3};
use craft_mesh as cm;
use std::collections::BTreeMap;

/// One imported object: its mesh, flat colour and texture image file.
pub struct Part {
    pub name: String,
    pub mesh: Mesh,
    pub color: [u8;3],
    pub texture: Option<usize>,
}

fn bad(why: impl std::fmt::Display) -> EngineError { EngineError::Param(format!("can't use this model: {why}")) }

fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0,1.0);
    let s = if c<=0.003_130_8 { c*12.92 } else { 1.055*c.powf(1.0/2.4)-0.055 };
    (s*255.0).round() as u8
}

/// Reads a model and the images it uses. `files` holds what the model refers to, by file name.
pub fn read(data: &[u8],format: &str,files: &BTreeMap<String,Vec<u8>>) -> Result<(Vec<Part>,Vec<Option<Vec<u8>>>)> {
    let file_name = |uri: &str| uri.rsplit(['/','\\']).next().unwrap_or(uri).to_string();
    let mut resolve = |uri: &str| files.get(&file_name(uri)).cloned();
    let limits = cm::Limits::default();
    let scene = match format {
        "glb" | "gltf" => cm::gltf::read(data,&limits,&mut resolve),
        "fbx" => cm::fbx::read(data,&limits,&mut resolve),
        _ => return Err(bad("the format is glb, gltf or fbx")),
    }.map_err(bad)?;
    let images = scene.images.iter().map(|i| i.data.clone().or_else(|| i.uri.as_deref().and_then(|u| files.get(&file_name(u)).cloned()))).collect();
    // every node with a mesh, with its transform from the root
    let mut todo: Vec<(usize,cm::Mat4,u32)> = scene.roots.iter().map(|&n| (n,cm::IDENTITY,0)).collect();
    let mut parts = Vec::new();
    let mut visited = 0;
    while let Some((n,above,depth)) = todo.pop() {
        visited += 1;
        let Some(node) = scene.nodes.get(n) else { continue };
        if depth>64 || visited>10_000 { return Err(bad("its node tree is too large")); }
        let world = cm::mat_mul(&above,&node.transform);
        todo.extend(node.children.iter().map(|&c| (c,world,depth+1)));
        let Some(source) = node.mesh.and_then(|m| scene.meshes.get(m)) else { continue };
        let uvs = source.uv_sets.first();
        for part in &source.parts {
            let mut mesh = Mesh::default();
            let mut map = BTreeMap::new();
            let mut at = 0;
            // no sizes means every face is a triangle
            let sizes = if part.face_sizes.is_empty() { vec![3; part.corners.len()/3] } else { part.face_sizes.clone() };
            for &size in &sizes {
                let Some(corners) = part.corners.get(at..at+size as usize) else { break };
                at += size as usize;
                if !(3..=64).contains(&corners.len()) { continue; }
                let mut face = Vec::new();
                let mut uv = Vec::new();
                for c in corners {
                    let Some(&p) = source.positions.get(c.position as usize) else { return Err(bad("a face points outside the mesh")) };
                    face.push(*map.entry(c.position).or_insert_with(|| {
                        mesh.verts.push(cm::transform_point(&world,p).map(|x| x as f32));
                        mesh.verts.len()-1
                    }));
                    if let Some(&t) = uvs.and_then(|u| u.get(c.uv as usize)) { uv.push(t); }
                }
                mesh.faces.push(face);
                mesh.uvs.push(uv);
            }
            if mesh.faces.is_empty() { continue; }
            let material = part.material.and_then(|m| scene.materials.get(m));
            let texture = material.and_then(|m| m.base_color_texture.as_ref()).map(|t| t.image);
            let color = material.map_or([200;3],|m| [0,1,2].map(|i| srgb(m.base_color[i])));
            let name = if node.name.is_empty() { format!("part {}",parts.len()+1) } else { node.name.clone() };
            if parts.len()>=64 { return Err(bad("it has more than 64 parts")); }
            parts.push(Part{name,mesh,color,texture});
        }
    }
    if parts.is_empty() { return Err(bad("there is no mesh in it")); }
    fit(&mut parts);
    for part in &mut parts {
        part.mesh = std::mem::take(&mut part.mesh).checked().ok_or_else(|| bad("a part has over 20000 faces or vertices"))?;
    }
    Ok((parts,images))
}

// models come in any unit: centre them and make the longest side 2
fn fit(parts: &mut [Part]) {
    let (mut lo,mut hi) = ([f32::MAX;3],[f32::MIN;3]);
    for v in parts.iter().flat_map(|p| &p.mesh.verts) {
        for x in 0..3 { lo[x] = lo[x].min(v[x]); hi[x] = hi[x].max(v[x]); }
    }
    let size = (0..3).map(|x| hi[x]-lo[x]).fold(1e-6,f32::max);
    let mid: V3 = [0,1,2].map(|x| (lo[x]+hi[x])/2.0);
    for v in parts.iter_mut().flat_map(|p| &mut p.mesh.verts) {
        *v = [0,1,2].map(|x| (v[x]-mid[x])*2.0/size);
    }
}

/// A mesh as a binary glTF file, with its UVs.
pub fn write_glb(name: &str,mesh: &Mesh) -> Result<Vec<u8>> {
    let mut uvs = Vec::new();
    let mut part = cm::Part::default();
    for (i,face) in mesh.faces.iter().enumerate() {
        part.face_sizes.push(face.len() as u32);
        for (&v,uv) in face.iter().zip(mesh.face_uv(i)) {
            part.corners.push(cm::Corner{position: v as u32, normal: cm::NONE, uv: uvs.len() as u32});
            uvs.push(uv);
        }
    }
    let out = cm::Mesh{name: name.into(), positions: mesh.verts.iter().map(|v| v.map(f64::from)).collect(), uv_sets: vec![uvs], parts: vec![part], ..Default::default()};
    let node = cm::Node{name: name.into(), mesh: Some(0), ..Default::default()};
    let scene = cm::Scene{meshes: vec![out], nodes: vec![node], roots: vec![0], ..Default::default()};
    cm::gltf::write_glb(&scene,&cm::Limits::default()).map_err(bad)
}
