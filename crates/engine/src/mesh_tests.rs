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
    let dl = anicraft_doc::eval::evaluate(&s.doc, 0);
    assert_eq!(dl.items.len(), 12);
}
