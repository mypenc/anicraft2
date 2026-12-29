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
