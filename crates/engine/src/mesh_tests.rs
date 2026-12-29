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

fn pixel(s: &Session, frame: u32, x: u32, y: u32) -> [u8; 3] {
    let px = anicraft_doc::decode_png(&crate::render_png(&s.doc, frame, 1.0).unwrap()).unwrap();
    let i = ((y * px.width + x) * 4) as usize;
    [px.rgba[i], px.rgba[i + 1], px.rgba[i + 2]]
}

#[test]
fn crossing_objects_render_in_the_right_order() {
    use anicraft_mesh3d::scene::{Obj, Pose, Scene};
    let mut s = Session::default();
    let card = |rot: f32, color: [u8; 3]| Obj { mesh: anicraft_mesh3d::Mesh::quad(3.0, 3.0), pose: Pose { rot: [0.0, rot, 0.0], ..Default::default() }, color: Some(color), ink: Some(0.0), ..Default::default() };
    let mut scene = Scene { objs: vec![card(45.0, [255, 0, 0]), card(-45.0, [0, 0, 255])], ..Default::default() };
    scene.cam.insert(0, Pose::default());
    let made = s.execute("library.save_3d", &json!({"name": "X", "scene": scene})).unwrap();
    s.execute("library.place", &json!({"symbol": made["symbol"], "x": 200, "y": 200})).unwrap();
    let (left, right) = (pixel(&s, 0, 160, 200), pixel(&s, 0, 240, 200));
    assert_ne!(left, right, "each card is in front on its own side");
    for p in [left, right] {
        assert!(p == [255, 0, 0] || p == [0, 0, 255], "{p:?}");
    }
}

#[test]
fn animated_artwork_plays_on_a_plane() {
    let mut s = Session::default();
    let art = s.execute("library.new_symbol", &json!({"name": "Card"})).unwrap();
    s.execute("draw.rect", &json!({"x": -60, "y": -60, "w": 120, "h": 120, "fill": "#00ff00", "object": false})).unwrap();
    s.execute("symbol.exit", &json!({})).ok();
    let id = art["symbol"].as_u64().unwrap();
    // a second, empty keyframe: the artwork blinks
    let sym = s.doc.library.iter_mut().find(|y| y.id.0 == id).unwrap();
    let layer = std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(sym).timeline.layers[0]);
    layer.keyframes.push(std::sync::Arc::new(anicraft_doc::Keyframe::new(1, 1)));
    let made = s.execute("library.add_plane", &json!({"graphic": id})).unwrap();
    let mut doc_session = Session::default();
    doc_session.doc = s.doc.clone();
    let root = std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut doc_session.doc.scenes[0]).timeline.layers[0]);
    std::sync::Arc::make_mut(&mut root.keyframes[0]).duration = 10;
    let element = anicraft_doc::Element { id: anicraft_doc::ElementId(9_000), name: String::new(), transform: anicraft_geom::Affine::translate(200.0, 200.0), color: Default::default(), kind: anicraft_doc::ElementKind::Symbol { symbol: anicraft_doc::SymbolId(made["symbol"].as_u64().unwrap()), loop_mode: Default::default(), first_frame: 0, blend: Default::default(), filters: Vec::new(), events: Vec::new(), pivot: None } };
    std::sync::Arc::make_mut(&mut root.keyframes[0]).elements = vec![std::sync::Arc::new(element)];
    assert_eq!(pixel(&doc_session, 0, 200, 200), [0, 255, 0]);
    assert_eq!(pixel(&doc_session, 1, 200, 200), [255, 255, 255]);
    assert_eq!(pixel(&doc_session, 2, 200, 200), [0, 255, 0]);
}

#[test]
fn a_sound_on_the_left_is_louder_in_the_left_ear() {
    let mut s = Session::default();
    // one second of 8 kHz mono 16-bit
    let mut wav = b"RIFF".to_vec();
    wav.extend(16036u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for part in [&16u32.to_le_bytes()[..], &1u16.to_le_bytes(), &1u16.to_le_bytes(), &8000u32.to_le_bytes(), &16000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()] {
        wav.extend(part);
    }
    wav.extend(b"data");
    wav.extend(16000u32.to_le_bytes());
    wav.extend(std::iter::repeat_n(16u8, 16000));
    let sound = anicraft_doc::sound::Sound::from_data(anicraft_doc::SoundId(7000), "beep", wav).unwrap();
    s.doc.sounds.push(std::sync::Arc::new(sound));
    let made = s.execute("library.add_speaker", &json!({"sound": 7000})).unwrap();
    s.execute("library.set_pose", &json!({"symbol": made["symbol"], "object": 0, "frame": 0, "pose": {"pos": [-4.0, 0.0, 0.0], "rot": [0.0, 0.0, 0.0], "scale": 1.0}})).unwrap();
    assert!(!anicraft_doc::sound::has_sounds(&s.doc), "not on the stage yet");
    s.execute("library.place", &json!({"symbol": made["symbol"], "x": s.doc.stage.width / 2, "y": s.doc.stage.height / 2})).unwrap();
    let voices = anicraft_doc::sound::voices(&s.doc, 8000);
    let (left, right) = voices[0].envelope.as_ref().unwrap().gain(0);
    assert!(left > right && right > 0.0, "{left} {right}");
    assert!(anicraft_doc::sound::has_sounds(&s.doc));
}
