use crate::Session;
use serde_json::json;

#[test]
fn mesh_save_undoes() {
    let mut s = Session::default();
    let p = json!({"name": "Cube", "mesh": anicraft_mesh3d::Mesh::cube()});
    assert!(s.execute("library.save_mesh", &p).is_ok());
    assert_eq!(s.doc.library_tree.meshes.len(), 1);
    assert!(s.execute("edit.undo", &json!({})).is_ok());
    assert!(s.doc.library_tree.meshes.is_empty());
    assert!(s.execute("library.save_mesh", &json!({"name": "x", "mesh": {"verts": [], "faces": [[0, 1, 2]]}})).is_err());
}

#[test]
fn mesh_item_is_placed_and_tweened() {
    let mut s = crate::Session::default();
    let obj = anicraft_mesh3d::scene::Obj { name: "c".into(), mesh: anicraft_mesh3d::Mesh::cube(), ..Default::default() };
    let scene = anicraft_mesh3d::scene::Scene { objs: vec![obj], ..Default::default() };
    let saved = s.execute("library.save_3d", &serde_json::json!({"name": "Box", "flat": true, "scene": scene})).unwrap();
    s.execute("library.place", &serde_json::json!({"symbol": saved["symbol"], "x": 200, "y": 200})).unwrap();
    let dl = anicraft_doc::evaluate(&s.doc, 0);
    assert_eq!(dl.items.len(), 12);
}

#[test]
fn mesh_texture_swaps_to_a_graphic() {
    let mut s = Session::default();
    let pixels = anicraft_doc::Bitmap::from_rgba(anicraft_doc::BitmapId(1), "t", 2, 2, vec![255; 16]).unwrap();
    let texture = anicraft_doc::base64_encode(&pixels.png);
    let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3";
    let made = s.execute("library.import_obj", &json!({"name": "Tri", "obj": obj, "texture": texture})).unwrap();
    assert_eq!(s.doc.bitmaps.len(), 1);
    s.execute("library.place", &json!({"symbol": made["symbol"], "x": 100, "y": 100})).unwrap();
    assert!(anicraft_doc::evaluate(&s.doc, 0).items.iter().any(|i| i.image.is_some()));
    let g = s.execute("library.new_symbol", &json!({"name": "Skin", "edit": false})).unwrap();
    s.execute("library.set_material", &json!({"symbol": made["symbol"], "tex": {"Graphic": g["symbol"]}})).unwrap();
    let dl = anicraft_doc::evaluate(&s.doc, 0);
    assert!(dl.items.iter().all(|i| i.image.is_none()));
    assert!(dl.items.iter().any(|i| i.masks.is_some()));
}

#[test]
fn glb_and_obj_round_trip() {
    let cube = anicraft_mesh3d::Mesh::cube();
    assert_eq!(anicraft_mesh3d::Mesh::from_obj(&cube.to_obj()).unwrap().faces.len(), 6);
    let glb = crate::mesh_io::write_glb("Cube", &cube).unwrap();
    let mut s = Session::default();
    let p = json!({"name": "Back", "format": "glb", "data": anicraft_doc::base64_encode(&glb)});
    let made = s.execute("library.import_model", &p).unwrap();
    let item = &s.doc.library_tree.items3d[&made["symbol"].as_u64().unwrap()];
    assert!(item.flat && !item.scene.objs[0].mesh.faces.is_empty());
    assert!(s.execute("library.import_model", &json!({"name": "x", "format": "fbx", "data": "AAAA"})).is_err());
}
