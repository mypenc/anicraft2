//! Library management (ADR 0050): folders, renaming, moving, duplicating and deleting items,
//! use counts and unused items, bitmap smoothing, and Swap Symbol.
//!
//! An item or folder is named in params as `{"symbol": id}`, `{"bitmap": id}`, `{"sound": id}`
//! or `{"folder": id}`. Sorting and filtering the list are views (the shell's); `library.items`
//! gives a script everything it needs to do the same.

use crate::params::*;
use crate::{CommandSpec, EngineError, Result, Session};
use anicraft_doc::library::{MAX_FOLDER_DEPTH, MAX_FOLDERS};
use anicraft_doc::{BitmapId, ElementKind, FolderId, Layer, LayerId, LibraryEntry, LibraryFolder, LibraryItem, Paint, SoundId, Symbol, SymbolId, SymbolKind, Timeline};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub fn specs() -> Vec<CommandSpec> {
    let c = |id, label, menu, shortcut, params, mutates, run| CommandSpec { id, label, menu, shortcut, params, mutates, run };
    vec![
        c("library.items", "List Library", "", None, "{} every folder (id, name, parent, path) and item (symbol | bitmap | sound id, kind, name, folder, path, uses, unused) in Library order; `uses` counts instances, bitmap fills and keyframe sounds once per keyframe", false, items as crate::RunFn),
        c(
            "library.new_symbol",
            "New Symbol…",
            "Insert",
            Some("Ctrl+F8"),
            "{name? (default: the next free “Symbol n”), kind?: graphic|movie_clip|button (default: graphic), folder?: Library folder id (default: the top level), edit?: bool (default: true: open the new symbol for editing)} → {symbol, name, kind}: creates an empty symbol in the Library without placing it on the stage",
            true,
            new_symbol,
        ),
        c("library.new_folder", "New Folder", "", None, "{name? (default: the next free “Folder n”), parent?: folder id} → {folder, name}; names are unique within a folder (case aside) and can't hold “/”", true, new_folder),
        c("library.save_mesh", "Save 3D Mesh", "", None, "{name, mesh: {verts, faces}} saves a 3D mesh in the document, replacing one of the same name", true, save_mesh),
        c("library.save_3d", "Save 3D Item", "", None, "{name, flat: true for meshD | false for threeD, scene: {objs, cam}} → {symbol, name}: saves a 3D library item, replacing the 3D item of that name", true, save_3d),
        c("library.import_obj", "Import OBJ as meshD", "", None, "{name, obj: OBJ text, texture?: base64 image} → {symbol, name, bitmap?}: a meshD item; the texture becomes a library bitmap", true, import_obj),
        c("library.set_material", "Set meshD Material", "", None, "{symbol, object?: index (default 0), tex: {Bitmap: id} | {Graphic: id} | null, color?: [r, g, b], glow?: toon emission strength (no lights or shadows), ink?: outline width, 0 for none}", true, set_material),
        c("library.import_model", "Import glTF or FBX", "", None, "{name, format: glb | gltf | fbx, data: base64, files?: {file name: base64}} → {symbol, name, bitmaps}: a meshD (one part) or threeD item; textures become library bitmaps", true, import_model),
        c("library.add_plane", "Add 2D Plane", "", None, "{graphic: symbol id, target?: 3D item id (default: a new threeD item)} → {symbol, object}: puts a graphic or movie clip in 3D as a flat animated card", true, add_plane),
        c("library.set_pose", "Pose 3D Object", "", None, "{symbol, object?: index (omit for the camera), pose: {pos, rot, scale}, frame, key?: bool}", true, set_pose),
        c("library.set_ease", "Ease 3D Keyframe", "", None, "{symbol, object?: index (omit for the camera), frame, ease: [family 0-8, direction 0-2] | null (linear)}: eases the motion from the key at or before the frame", true, set_ease),
        c("library.add_speaker", "Add soundD", "", None, "{sound: library sound id, target?: 3D item id (default: a new threeD item)} → {symbol, object}: a sound placed in 3D, panned and faded by the camera", true, add_speaker),
        c("library.set_speaker", "Set soundD", "", None, "{symbol, object, volume?: 0-1, loop?: bool}", true, set_speaker),
        c("library.set_uvs", "Edit meshD UVs", "", None, "{symbol, object?: index (default 0), uvs: per face, per corner [u, v]}", true, set_uvs),
        c("library.set_scene", "Edit 3D Scene", "", None, "{scene: {objs, cam}} replaces the document's 3D scene", true, set_scene),
        c("library.rename", "Rename", "", None, "{symbol | bitmap | sound | folder: id, name} renames a Library item or folder; the name must be free in its folder (case aside) and can't hold “/”", true, rename),
        c("library.move", "Move to Folder", "", None, "{items: [{symbol | bitmap | sound | folder: id}, ..], to: folder id | null (the top level)} moves items and folders (with what they hold) into a folder; a folder can't go inside itself, and a name the folder already has stops the move", true, move_to),
        c("library.duplicate", "Duplicate Symbol", "", None, "{symbol, name? (default: “<name> copy”)} → {symbol, name}: a copy in the same folder, with its own layers and elements and no linkage class", true, duplicate),
        c("library.delete", "Delete", "", None, "{items: [{symbol | bitmap | sound | folder: id}, ..]} deletes items and folders with everything in them; instances of deleted symbols, shapes filled with deleted bitmaps and keyframes' deleted sounds go too (asks first when anything deleted is in use or a folder isn't empty)", true, delete),
        c("library.unused", "Select Unused Items", "", None, "{} → {items: [..]} the items nothing in the movie reaches: not in a scene, nor inside a symbol that is; symbols with a linkage class count as used", false, unused),
        c("library.delete_unused", "Delete Unused Items", "", None, "{} deletes every item `library.unused` lists (asks first)", true, delete_unused),
        c("library.set_smoothing", "Allow Smoothing", "", None, "{bitmap, on?: bool (default: toggle)} whether the bitmap is filtered when scaled or turned (off: hard-edged pixels)", true, set_smoothing),
        c("element.swap_bitmap", "Swap Bitmap", "", None, "{bitmap} the selected bitmaps and bitmap-filled shapes show another bitmap: a placed bitmap keeps its transform and top-left corner and takes the new bitmap's size; a bitmap fill keeps its shape and fill transform", true, |s, p| s.each_layer(false, |s| swap_bitmap(s, p))),
        c("element.swap_symbol", "Swap Symbol", "", None, "{symbol} the selected instances show another symbol, keeping their transform, colour effect, blending, filters, looping, actions and instance name", true, |s, p| s.each_layer(false, |s| swap_symbol(s, p))),
    ]
}

/// Most entries one command takes.
const MAX_ENTRIES: usize = 100_000;

/// The entry a JSON object names: `{"symbol": id}`, `{"bitmap": id}`, `{"sound": id}`,
/// `{"data": id}` (a data table, ADR 0118) or `{"folder": id}`.
pub(crate) fn entry_of(v: &Value) -> Result<LibraryEntry> {
    let id = |k: &str| v.get(k).and_then(Value::as_u64);
    match (id("symbol"), id("bitmap"), id("sound"), id("data"), id("folder")) {
        (Some(i), None, None, None, None) => Ok(LibraryEntry::Item(LibraryItem::Symbol(SymbolId(i)))),
        (None, Some(i), None, None, None) => Ok(LibraryEntry::Item(LibraryItem::Bitmap(BitmapId(i)))),
        (None, None, Some(i), None, None) => Ok(LibraryEntry::Item(LibraryItem::Sound(SoundId(i)))),
        (None, None, None, Some(i), None) => Ok(LibraryEntry::Item(LibraryItem::Data(anicraft_doc::DataId(i)))),
        (None, None, None, None, Some(i)) => Ok(LibraryEntry::Folder(FolderId(i))),
        _ => Err(EngineError::Param("name one Library entry: {\"symbol\" | \"bitmap\" | \"sound\" | \"data\" | \"folder\": id}".into())),
    }
}

/// `entry` as params name it.
pub fn entry_json(e: LibraryEntry) -> Value {
    match e {
        LibraryEntry::Item(LibraryItem::Symbol(i)) => json!({"symbol": i.0}),
        LibraryEntry::Item(LibraryItem::Bitmap(i)) => json!({"bitmap": i.0}),
        LibraryEntry::Item(LibraryItem::Sound(i)) => json!({"sound": i.0}),
        LibraryEntry::Item(LibraryItem::Data(i)) => json!({"data": i.0}),
        LibraryEntry::Folder(f) => json!({"folder": f.0}),
    }
}

/// The entries in list `key`, each checked to exist (no repeats).
pub(crate) fn entries_of(s: &Session, p: &Value, key: &str) -> Result<Vec<LibraryEntry>> {
    let list = p.get(key).and_then(Value::as_array).ok_or_else(|| EngineError::Param(format!("param '{key}' must be a list of Library entries")))?;
    if list.len() > MAX_ENTRIES {
        return Err(EngineError::Param(format!("at most {MAX_ENTRIES} entries")));
    }
    let mut out = Vec::with_capacity(list.len());
    let mut seen = HashSet::new();
    for v in list {
        let e = entry_of(v)?;
        if !s.doc.has_entry(e) {
            return Err(EngineError::State(format!("the Library has no {}", describe(e))));
        }
        if seen.insert(e) {
            out.push(e);
        }
    }
    Ok(out)
}

fn describe(e: LibraryEntry) -> String {
    match e {
        LibraryEntry::Item(LibraryItem::Symbol(i)) => format!("symbol {}", i.0),
        LibraryEntry::Item(LibraryItem::Bitmap(i)) => format!("bitmap {}", i.0),
        LibraryEntry::Item(LibraryItem::Sound(i)) => format!("sound {}", i.0),
        LibraryEntry::Item(LibraryItem::Data(i)) => format!("data table {}", i.0),
        LibraryEntry::Folder(f) => format!("folder {}", f.0),
    }
}

pub(crate) fn opt_folder(s: &Session, p: &Value, key: &str) -> Result<Option<FolderId>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let id = v.as_u64().map(FolderId).ok_or_else(|| EngineError::Param(format!("param '{key}' must be a folder id or null")))?;
            if s.doc.folder(id).is_none() {
                return Err(EngineError::State(format!("the Library has no folder {}", id.0)));
            }
            Ok(Some(id))
        }
    }
}

/// The symbol type `key` names (`graphic`, `movie_clip` or `button`).
pub(crate) fn kind_of(key: &str) -> Result<SymbolKind> {
    match key {
        "graphic" => Ok(SymbolKind::Graphic),
        "movie_clip" | "movie clip" => Ok(SymbolKind::MovieClip),
        "button" => Ok(SymbolKind::Button),
        _ => Err(EngineError::Param(format!("unknown symbol type '{key}' (graphic, movie_clip or button)"))),
    }
}

pub(crate) fn kind_key(k: SymbolKind) -> &'static str {
    match k {
        SymbolKind::Graphic => "graphic",
        SymbolKind::MovieClip => "movie_clip",
        SymbolKind::Button => "button",
    }
}

fn items(s: &mut Session, _: &Value) -> Result<Value> {
    let d = &s.doc;
    let uses = d.library_uses();
    let unused: HashSet<LibraryItem> = d.unused_items().into_iter().collect();
    let folders: Vec<Value> = d
        .library_tree
        .folders
        .iter()
        .map(|f| json!({"folder": f.id.0, "name": f.name, "parent": f.parent.map(|p| p.0), "path": d.entry_path(LibraryEntry::Folder(f.id))}))
        .collect();
    let items: Vec<Value> = d
        .library_items()
        .map(|i| {
            let e = LibraryEntry::Item(i);
            let mut v = entry_json(e);
            v["name"] = json!(d.item_name(i));
            v["folder"] = json!(d.parent_of(e).map(|f| f.0));
            v["path"] = json!(d.entry_path(e));
            v["uses"] = json!(uses.get(&i).copied().unwrap_or(0));
            v["unused"] = json!(unused.contains(&i));
            match i {
                LibraryItem::Symbol(id) => {
                    if let Some(sym) = d.symbol(id) {
                        v["kind"] = json!(kind_key(sym.kind));
                        v["frames"] = json!(sym.timeline.frame_count());
                        v["linkage"] = json!(sym.linkage.as_ref().map(|l| &l.class));
                    }
                }
                LibraryItem::Bitmap(id) => {
                    if let Some(b) = d.bitmap(id) {
                        v["kind"] = json!("bitmap");
                        v["width"] = json!(b.width);
                        v["height"] = json!(b.height);
                        v["smoothing"] = json!(b.smoothing);
                    }
                }
                LibraryItem::Sound(id) => {
                    if let Some(x) = d.sound(id) {
                        v["kind"] = json!("sound");
                        v["seconds"] = json!(x.seconds());
                    }
                }
                LibraryItem::Data(id) => {
                    if let Some(t) = d.data_table(id) {
                        v["kind"] = json!("data");
                        v["rows"] = json!(t.rows());
                        v["columns"] = json!(t.columns.len());
                    }
                }
            }
            v
        })
        .collect();
    Ok(json!({"folders": folders, "items": items, "unused": unused.len()}))
}

fn new_symbol(s: &mut Session, p: &Value) -> Result<Value> {
    let folder = opt_folder(s, p, "folder")?;
    let kind = opt_str(p, "kind")?.map(kind_of).transpose()?.unwrap_or(SymbolKind::Graphic);
    let edit = opt_bool(p, "edit")?.unwrap_or(true);
    let name = match opt_str(p, "name")? {
        Some(n) => s.doc.check_name(folder, n, None).map_err(|e| EngineError::Param(e.to_string()))?,
        None => s.doc.numbered_name(folder, "Symbol", s.doc.library.len() + 1),
    };
    let id = SymbolId(s.doc.alloc_id());
    let layer = Layer::new(LayerId(s.doc.alloc_id()), "Layer 1");
    let sym = Symbol { id, name: name.clone(), kind, linkage: None, scale_grid_kept: None, scale_grid: None, timeline: Timeline { layers: vec![Arc::new(layer)] } };
    s.doc.library.push(Arc::new(sym));
    if folder.is_some() {
        s.doc.place_entry(LibraryEntry::Item(LibraryItem::Symbol(id)), folder);
    }
    if edit {
        crate::editing::edit(s, &json!({"symbol": id.0}))?;
    }
    Ok(json!({"symbol": id.0, "name": name, "kind": kind_key(kind)}))
}

fn new_folder(s: &mut Session, p: &Value) -> Result<Value> {
    let parent = opt_folder(s, p, "parent")?;
    if s.doc.library_tree.folders.len() >= MAX_FOLDERS {
        return Err(EngineError::State(format!("the Library holds at most {MAX_FOLDERS} folders")));
    }
    if parent.is_some_and(|f| s.doc.folder_depth(f) >= MAX_FOLDER_DEPTH) {
        return Err(EngineError::State(format!("folders nest at most {MAX_FOLDER_DEPTH} deep")));
    }
    let name = match opt_str(p, "name")? {
        Some(n) => s.doc.check_name(parent, n, None).map_err(|e| EngineError::Param(e.to_string()))?,
        None => s.doc.numbered_name(parent, "Folder", 1),
    };
    let id = FolderId(s.doc.alloc_id());
    Arc::make_mut(&mut s.doc.library_tree).folders.push(LibraryFolder { id, name: name.clone(), parent });
    Ok(json!({"folder": id.0, "name": name}))
}

fn set_scene(s: &mut Session, p: &Value) -> Result<Value> {
    let scene = p.get("scene").and_then(|v| serde_json::from_value::<anicraft_mesh3d::scene::Scene>(v.clone()).ok()).and_then(|v| v.checked());
    let Some(scene) = scene else { return Err(EngineError::Param("scene is missing or invalid".into())) };
    Arc::make_mut(&mut s.doc.library_tree).scene = scene;
    Ok(json!({}))
}

fn save_3d(s: &mut Session, p: &Value) -> Result<Value> {
    let wanted = str_req(p, "name")?.to_string();
    let flat = opt_bool(p, "flat")?.unwrap_or(false);
    let scene = p.get("scene").and_then(|v| serde_json::from_value::<anicraft_mesh3d::scene::Scene>(v.clone()).ok()).and_then(|v| v.checked());
    let Some(scene) = scene else { return Err(EngineError::Param("scene is missing or invalid".into())) };
    let old = s.doc.library.iter().find(|y| y.name == wanted && s.doc.library_tree.items3d.contains_key(&y.id.0)).map(|y| y.id);
    let (id, name) = match old {
        Some(id) => (id, wanted),
        None => {
            let name = s.doc.check_name(None, &wanted, None).unwrap_or_else(|_| s.doc.numbered_name(None, &wanted, 2));
            let id = SymbolId(s.doc.alloc_id());
            let layer = Layer::new(LayerId(s.doc.alloc_id()), "Layer 1");
            s.doc.library.push(Arc::new(Symbol { id, name: name.clone(), kind: SymbolKind::Graphic, linkage: None, scale_grid_kept: None, scale_grid: None, timeline: Timeline { layers: vec![Arc::new(layer)] } }));
            (id, name)
        }
    };
    // the symbol's timeline spans the 3D keys, so graphic looping plays them
    let frames = scene.length();
    if let Some(sym) = s.doc.library.iter_mut().find(|y| y.id == id) {
        for layer in &mut Arc::make_mut(sym).timeline.layers {
            if let Some(k) = Arc::make_mut(layer).keyframes.first_mut() {
                Arc::make_mut(k).duration = frames;
            }
        }
    }
    Arc::make_mut(&mut s.doc.library_tree).items3d.insert(id.0, anicraft_mesh3d::scene::Item { flat, scene });
    Ok(json!({"symbol": id.0, "name": name}))
}

fn import_obj(s: &mut Session, p: &Value) -> Result<Value> {
    let wanted = str_req(p, "name")?.to_string();
    let mesh = anicraft_mesh3d::Mesh::from_obj(str_req(p, "obj")?).ok_or_else(|| EngineError::Param("not a usable OBJ mesh".into()))?;
    let tex = match opt_str(p, "texture")? {
        Some(data) => Some(add_texture(s, &wanted, anicraft_doc::base64_decode(data).ok_or_else(|| EngineError::Param("texture isn't base64".into()))?)?),
        None => None,
    };
    let name = s.doc.check_name(None, &wanted, None).unwrap_or_else(|_| s.doc.numbered_name(None, "meshD", 1));
    let obj = anicraft_mesh3d::scene::Obj { name: name.clone(), mesh, tex: tex.map(anicraft_mesh3d::scene::Tex::Bitmap), ..Default::default() };
    let scene = anicraft_mesh3d::scene::Scene { objs: vec![obj], ..Default::default() };
    let mut out = save_3d(s, &json!({"name": name, "flat": true, "scene": scene}))?;
    out["bitmap"] = json!(tex);
    Ok(out)
}

/// Adds image data to the library as a bitmap.
fn add_texture(s: &mut Session, name: &str, data: Vec<u8>) -> Result<u64> {
    let png = anicraft_doc::image_to_png(data).map_err(|_| EngineError::Param("the texture isn't a readable image".into()))?;
    let id = s.doc.alloc_id();
    let name = s.doc.numbered_name(None, &format!("{name} texture"), 1);
    let bitmap = anicraft_doc::Bitmap::from_png(BitmapId(id), name, png).ok_or_else(|| EngineError::Param("the texture can't be decoded".into()))?;
    s.doc.bitmaps.push(Arc::new(bitmap));
    Ok(id)
}

fn set_material(s: &mut Session, p: &Value) -> Result<Value> {
    let symbol = p.get("symbol").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("symbol is required".into()))?;
    let object = p.get("object").and_then(Value::as_u64).unwrap_or(0) as usize;
    let tex = match p.get("tex") {
        None => None,
        Some(v) => Some(serde_json::from_value::<Option<anicraft_mesh3d::scene::Tex>>(v.clone()).map_err(|_| EngineError::Param("tex is {Bitmap: id}, {Graphic: id} or null".into()))?),
    };
    let color = p.get("color").and_then(|v| serde_json::from_value::<[u8; 3]>(v.clone()).ok());
    let glow = p.get("glow").and_then(Value::as_f64).map(|g| g.clamp(0.0, 4.0) as f32);
    let obj = Arc::make_mut(&mut s.doc.library_tree).items3d.get_mut(&symbol).and_then(|i| i.scene.objs.get_mut(object));
    let Some(obj) = obj else { return Err(EngineError::Param("no such 3D object".into())) };
    if let Some(tex) = tex {
        obj.tex = tex;
    }
    obj.color = color.or(obj.color);
    obj.glow = glow.or(obj.glow);
    if let Some(ink) = p.get("ink").and_then(Value::as_f64) {
        obj.ink = Some(ink.clamp(0.0, 16.0) as f32);
    }
    Ok(json!({}))
}

fn set_uvs(s: &mut Session, p: &Value) -> Result<Value> {
    let symbol = p.get("symbol").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("symbol is required".into()))?;
    let object = p.get("object").and_then(Value::as_u64).unwrap_or(0) as usize;
    let uvs = p.get("uvs").and_then(|v| serde_json::from_value::<Vec<Vec<[f32; 2]>>>(v.clone()).ok()).ok_or_else(|| EngineError::Param("uvs is missing or invalid".into()))?;
    let obj = Arc::make_mut(&mut s.doc.library_tree).items3d.get_mut(&symbol).and_then(|i| i.scene.objs.get_mut(object));
    let Some(obj) = obj else { return Err(EngineError::Param("no such 3D object".into())) };
    let mut mesh = obj.mesh.clone();
    mesh.uvs = uvs;
    obj.mesh = mesh.checked().ok_or_else(|| EngineError::Param("uvs don't fit the mesh".into()))?;
    Ok(json!({}))
}

fn import_model(s: &mut Session, p: &Value) -> Result<Value> {
    let wanted = str_req(p, "name")?.to_string();
    let decode = |v: &str| anicraft_doc::base64_decode(v).ok_or_else(|| EngineError::Param("data isn't base64".into()));
    let data = decode(str_req(p, "data")?)?;
    let mut files = std::collections::BTreeMap::new();
    for (name, v) in p.get("files").and_then(Value::as_object).into_iter().flatten() {
        files.insert(name.clone(), decode(v.as_str().unwrap_or_default())?);
    }
    let (parts, images) = crate::mesh_io::read(&data, str_req(p, "format")?, &files)?;
    let mut bitmaps = std::collections::BTreeMap::new();
    let mut objs = Vec::new();
    for part in parts {
        let mut tex = None;
        if let Some(i) = part.texture {
            if !bitmaps.contains_key(&i)
                && let Some(Some(image)) = images.get(i)
                && let Ok(id) = add_texture(s, &wanted, image.clone())
            {
                bitmaps.insert(i, id);
            }
            tex = bitmaps.get(&i).map(|&id| anicraft_mesh3d::scene::Tex::Bitmap(id));
        }
        let color = if tex.is_some() { [255; 3] } else { part.color };
        objs.push(anicraft_mesh3d::scene::Obj { name: part.name, mesh: part.mesh, color: Some(color), tex, ..Default::default() });
    }
    let flat = objs.len() == 1;
    let scene = anicraft_mesh3d::scene::Scene { objs, ..Default::default() };
    let name = s.doc.check_name(None, &wanted, None).unwrap_or_else(|_| s.doc.numbered_name(None, &wanted, 2));
    let mut out = save_3d(s, &json!({"name": name, "flat": flat, "scene": scene}))?;
    out["bitmaps"] = json!(bitmaps.len());
    Ok(out)
}

fn add_plane(s: &mut Session, p: &Value) -> Result<Value> {
    let graphic = p.get("graphic").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("graphic is required".into()))?;
    if s.doc.library_tree.items3d.contains_key(&graphic) {
        return Err(EngineError::Param("a plane shows 2D artwork, not a 3D item".into()));
    }
    let sym = s.doc.symbol(SymbolId(graphic)).ok_or_else(|| EngineError::Param("no such symbol".into()))?;
    let art_name = sym.name.clone();
    // the card covers everything the artwork reaches on any keyframe
    let mut bounds: Option<(f32, f32, f32, f32)> = None;
    for element in sym.timeline.layers.iter().flat_map(|l| &l.keyframes).flat_map(|k| &k.elements).take(2_000) {
        let r = element.bounds(&s.doc);
        if [r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|v| v.is_finite()) && r.max.x > r.min.x && r.max.y > r.min.y {
            let b = bounds.unwrap_or((r.min.x, r.min.y, r.max.x, r.max.y));
            bounds = Some((b.0.min(r.min.x), b.1.min(r.min.y), b.2.max(r.max.x), b.3.max(r.max.y)));
        }
    }
    let (x0, y0, x1, y1) = bounds.unwrap_or((-128.0, -128.0, 128.0, 128.0));
    let rect = [x0 - 4.0, y0 - 4.0, x1 - x0 + 8.0, y1 - y0 + 8.0];
    let target = p.get("target").and_then(Value::as_u64);
    let (mut item, name) = match target {
        Some(id) => {
            let item = s.doc.library_tree.items3d.get(&id).cloned().ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
            let name = s.doc.symbol(SymbolId(id)).map(|y| y.name.clone()).ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
            (item, name)
        }
        None => (Default::default(), s.doc.numbered_name(None, &format!("{art_name} 3D"), 1)),
    };
    if item.scene.objs.len() >= 64 {
        return Err(EngineError::State("a 3D item holds at most 64 objects".into()));
    }
    if target.is_none() {
        item.scene.cam.insert(0, Default::default());
    }
    // 80 stage units to one 3D unit, so a new card looks its 2D size
    let mesh = anicraft_mesh3d::Mesh::quad(rect[2] / 80.0, rect[3] / 80.0);
    let object = item.scene.objs.len();
    // where the artwork sits around its registration point, so 2D layout carries over
    let pose = anicraft_mesh3d::scene::Pose { pos: [(rect[0] + rect[2] / 2.0) / 80.0, -(rect[1] + rect[3] / 2.0) / 80.0, 0.0], ..Default::default() };
    item.scene.objs.push(anicraft_mesh3d::scene::Obj { name: art_name, mesh, pose, tex: Some(anicraft_mesh3d::scene::Tex::Graphic(graphic)), plane: true, rect: Some(rect), ..Default::default() });
    let mut out = save_3d(s, &json!({"name": name, "flat": false, "scene": item.scene}))?;
    out["object"] = json!(object);
    Ok(out)
}

fn set_pose(s: &mut Session, p: &Value) -> Result<Value> {
    let symbol = p.get("symbol").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("symbol is required".into()))?;
    let pose = p.get("pose").and_then(|v| serde_json::from_value::<anicraft_mesh3d::scene::Pose>(v.clone()).ok()).filter(|p| p.pos.iter().chain(&p.rot).chain([&p.scale]).all(|v| v.is_finite()));
    let Some(pose) = pose else { return Err(EngineError::Param("pose is {pos, rot, scale}".into())) };
    let frame = p.get("frame").and_then(Value::as_u64).unwrap_or(0).min(9_999) as u32;
    let key = opt_bool(p, "key")?.unwrap_or(false);
    let object = p.get("object").and_then(Value::as_u64);
    let item = Arc::make_mut(&mut s.doc.library_tree).items3d.get_mut(&symbol).ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
    match object {
        None => {
            // an unkeyed camera is one key at the start
            let at = if key || !item.scene.cam.is_empty() && !item.scene.cam.keys().eq([&0]) { frame } else { 0 };
            item.scene.cam.insert(at, pose);
        }
        Some(i) => {
            let o = item.scene.objs.get_mut(i as usize).ok_or_else(|| EngineError::Param("no such 3D object".into()))?;
            if key || !o.keys.is_empty() {
                o.keys.insert(frame, pose);
            } else {
                o.pose = pose;
            }
        }
    }
    let frames = item.scene.length();
    if let Some(sym) = s.doc.library.iter_mut().find(|y| y.id.0 == symbol) {
        for layer in &mut Arc::make_mut(sym).timeline.layers {
            if let Some(k) = Arc::make_mut(layer).keyframes.first_mut() {
                Arc::make_mut(k).duration = frames;
            }
        }
    }
    Ok(json!({}))
}

fn set_ease(s: &mut Session, p: &Value) -> Result<Value> {
    let symbol = p.get("symbol").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("symbol is required".into()))?;
    let frame = p.get("frame").and_then(Value::as_u64).unwrap_or(0).min(9_999) as u32;
    let ease = serde_json::from_value::<Option<[u8; 2]>>(p.get("ease").cloned().unwrap_or(Value::Null)).ok();
    let Some(ease) = ease.filter(|e| e.is_none_or(|e| anicraft_mesh3d::scene::curve(e).is_some())) else {
        return Err(EngineError::Param("ease is [family 0-8, direction 0-2] or null".into()));
    };
    let item = Arc::make_mut(&mut s.doc.library_tree).items3d.get_mut(&symbol).ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
    let keys = match p.get("object").and_then(Value::as_u64) {
        Some(i) => &mut item.scene.objs.get_mut(i as usize).ok_or_else(|| EngineError::Param("no such 3D object".into()))?.keys,
        None => &mut item.scene.cam,
    };
    let Some((_, key)) = keys.range_mut(..=frame).next_back() else { return Err(EngineError::State("there is no keyframe to ease from".into())) };
    key.ease = ease;
    Ok(json!({}))
}

fn add_speaker(s: &mut Session, p: &Value) -> Result<Value> {
    let sound = p.get("sound").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("sound is required".into()))?;
    let label = s.doc.sound(SoundId(sound)).map(|x| x.name.clone()).ok_or_else(|| EngineError::Param("no such sound".into()))?;
    let (mut item, name) = match p.get("target").and_then(Value::as_u64) {
        Some(id) => {
            let item = s.doc.library_tree.items3d.get(&id).cloned().ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
            let name = s.doc.symbol(SymbolId(id)).map(|y| y.name.clone()).ok_or_else(|| EngineError::Param("no such 3D item".into()))?;
            (item, name)
        }
        None => {
            let mut item = anicraft_mesh3d::scene::Item::default();
            item.scene.cam.insert(0, Default::default());
            (item, s.doc.numbered_name(None, &format!("{label} 3D"), 1))
        }
    };
    if item.scene.objs.len() >= 64 {
        return Err(EngineError::State("a 3D item holds at most 64 objects".into()));
    }
    let object = item.scene.objs.len();
    item.scene.objs.push(anicraft_mesh3d::scene::Obj { name: format!("soundD {label}"), sound: Some(sound), ..Default::default() });
    let mut out = save_3d(s, &json!({"name": name, "flat": false, "scene": item.scene}))?;
    out["object"] = json!(object);
    Ok(out)
}

fn set_speaker(s: &mut Session, p: &Value) -> Result<Value> {
    let symbol = p.get("symbol").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("symbol is required".into()))?;
    let object = p.get("object").and_then(Value::as_u64).ok_or_else(|| EngineError::Param("object is required".into()))? as usize;
    let volume = p.get("volume").and_then(Value::as_f64).map(|v| v.clamp(0.0, 1.0) as f32);
    let looping = opt_bool(p, "loop")?;
    let obj = Arc::make_mut(&mut s.doc.library_tree).items3d.get_mut(&symbol).and_then(|i| i.scene.objs.get_mut(object)).filter(|o| o.sound.is_some());
    let Some(obj) = obj else { return Err(EngineError::Param("no such soundD".into())) };
    obj.volume = volume.or(obj.volume);
    obj.looping = looping.unwrap_or(obj.looping);
    Ok(json!({}))
}

fn save_mesh(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_req(p, "name")?.to_string();
    let mesh = p.get("mesh").and_then(|m| serde_json::from_value::<anicraft_mesh3d::Mesh>(m.clone()).ok()).and_then(|m| m.checked());
    let Some(mesh) = mesh else { return Err(EngineError::Param("mesh is missing or invalid".into())) };
    if name.is_empty() || name.len() > 128 || (s.doc.library_tree.meshes.len() >= 256 && !s.doc.library_tree.meshes.contains_key(&name)) {
        return Err(EngineError::Param("bad mesh name, or too many meshes".into()));
    }
    Arc::make_mut(&mut s.doc.library_tree).meshes.insert(name.clone(), mesh);
    Ok(json!({"name": name}))
}

pub(crate) fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    let e = entry_of(p)?;
    if !s.doc.has_entry(e) {
        return Err(EngineError::State(format!("the Library has no {}", describe(e))));
    }
    let name = s.doc.check_name(s.doc.parent_of(e), str_req(p, "name")?, Some(e)).map_err(|err| EngineError::Param(err.to_string()))?;
    let d = &mut s.doc;
    match e {
        LibraryEntry::Item(LibraryItem::Symbol(id)) => {
            if let Some(x) = d.library.iter_mut().find(|x| x.id == id) {
                Arc::make_mut(x).name = name.clone();
            }
        }
        LibraryEntry::Item(LibraryItem::Bitmap(id)) => {
            if let Some(x) = d.bitmaps.iter_mut().find(|x| x.id == id) {
                Arc::make_mut(x).name = name.clone();
            }
        }
        LibraryEntry::Item(LibraryItem::Sound(id)) => {
            if let Some(x) = d.sounds.iter_mut().find(|x| x.id == id) {
                Arc::make_mut(x).name = name.clone();
            }
        }
        LibraryEntry::Item(LibraryItem::Data(id)) => {
            // Commands name a table by its name, so no two tables share one, whatever folder
            // they are in (ADR 0118).
            if d.data.tables.iter().any(|t| t.id != id && t.name.to_lowercase() == name.to_lowercase()) {
                return Err(EngineError::Param(format!("another data table is already named “{name}”")));
            }
            if let Some(x) = Arc::make_mut(&mut d.data).tables.iter_mut().find(|x| x.id == id) {
                Arc::make_mut(x).name = name.clone();
            }
        }
        LibraryEntry::Folder(id) => {
            if let Some(f) = Arc::make_mut(&mut d.library_tree).folders.iter_mut().find(|f| f.id == id) {
                f.name = name.clone();
            }
        }
    }
    let mut v = entry_json(e);
    v["name"] = json!(name);
    Ok(v)
}

fn move_to(s: &mut Session, p: &Value) -> Result<Value> {
    let list = entries_of(s, p, "items")?;
    if p.get("to").is_none() {
        return Err(EngineError::Param("param 'to' is required: a folder id, or null for the top level".into()));
    }
    let to = opt_folder(s, p, "to")?;
    let mut moved = 0;
    for e in list {
        if s.doc.parent_of(e) == to {
            continue;
        }
        if let LibraryEntry::Folder(f) = e {
            if to.is_some_and(|t| s.doc.folder_within(t, f)) {
                return Err(EngineError::State(format!("“{}” can't go inside itself", s.doc.entry_name(e).unwrap_or(""))));
            }
            if to.map_or(0, |t| s.doc.folder_depth(t)) + s.doc.folder_height(f) > MAX_FOLDER_DEPTH {
                return Err(EngineError::State(format!("folders nest at most {MAX_FOLDER_DEPTH} deep")));
            }
        }
        let name = s.doc.entry_name(e).unwrap_or("").to_string();
        if s.doc.name_taken(to, &name, Some(e)) {
            let place = to.and_then(|t| s.doc.folder(t)).map_or_else(|| "The top level of the Library".to_string(), |f| format!("“{}”", f.name));
            return Err(EngineError::State(format!("{place} already has an item named “{name}”; rename one of them first")));
        }
        s.doc.place_entry(e, to);
        moved += 1;
    }
    Ok(json!({"moved": moved, "to": to.map(|f| f.0)}))
}

fn duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    let id = SymbolId(opt_u64(p, "symbol")?.ok_or_else(|| EngineError::Param("param 'symbol' is required".into()))?);
    let Some(src) = s.doc.symbol(id) else {
        return Err(EngineError::State(format!("no symbol with id {}", id.0)));
    };
    let parent = s.doc.parent_of(LibraryEntry::Item(LibraryItem::Symbol(id)));
    let name = match opt_str(p, "name")? {
        Some(n) => s.doc.check_name(parent, n, None).map_err(|e| EngineError::Param(e.to_string()))?,
        None => s.doc.unique_name(parent, &format!("{} copy", src.name)),
    };
    let copy = s.doc.duplicate_symbol(id, name.clone()).ok_or_else(|| EngineError::State(format!("no symbol with id {}", id.0)))?;
    Ok(json!({"symbol": copy.0, "name": name}))
}

/// What deleting `entries` takes: the items (folders expanded into what they hold) and the
/// folders.
pub(crate) fn deletion(s: &Session, entries: &[LibraryEntry]) -> (Vec<LibraryItem>, Vec<FolderId>) {
    let mut items: Vec<LibraryItem> = Vec::new();
    let mut folders: Vec<FolderId> = Vec::new();
    let add = |e: LibraryEntry, items: &mut Vec<LibraryItem>, folders: &mut Vec<FolderId>| match e {
        LibraryEntry::Item(i) if !items.contains(&i) => items.push(i),
        LibraryEntry::Folder(f) if !folders.contains(&f) => folders.push(f),
        _ => {}
    };
    for &e in entries {
        add(e, &mut items, &mut folders);
        if let LibraryEntry::Folder(f) = e {
            for inner in s.doc.folder_contents(f) {
                add(inner, &mut items, &mut folders);
            }
        }
    }
    (items, folders)
}

/// Takes every reference to `gone` off `tl` (instances, bitmap-filled shapes, keyframe sounds),
/// un-sharing only the layers and keyframes that had one. How many references went.
fn strip(tl: &mut Timeline, gone: &HashSet<LibraryItem>) -> usize {
    strip_in(tl, gone, 0)
}

/// [`strip`], inside groups too (ADR 0073): a group keeps its other members.
fn strip_in(tl: &mut Timeline, gone: &HashSet<LibraryItem>, depth: usize) -> usize {
    let refers = |e: &anicraft_doc::Element| match &e.kind {
        ElementKind::Symbol { symbol, .. } => gone.contains(&LibraryItem::Symbol(*symbol)),
        ElementKind::Shape(sh) => matches!(&sh.fill, Some(Paint::Bitmap { bitmap, .. }) if gone.contains(&LibraryItem::Bitmap(*bitmap))),
        ElementKind::Text(_) | ElementKind::Camera | ElementKind::Group { .. } => false,
    };
    let inside = |e: &anicraft_doc::Element| matches!(&e.kind, ElementKind::Group { members } if depth < anicraft_doc::MAX_GROUP_DEPTH && strip_needed(members, gone));
    let sounds = |k: &anicraft_doc::Keyframe| k.sound.as_ref().is_some_and(|f| gone.contains(&LibraryItem::Sound(f.sound)));
    let hit = |k: &anicraft_doc::Keyframe| sounds(k) || k.elements.iter().any(|e| refers(e) || inside(e));
    let mut n = 0;
    for l in tl.layers.iter_mut().filter(|l| l.keyframes.iter().any(|k| hit(k))) {
        for k in Arc::make_mut(l).keyframes.iter_mut().filter(|k| hit(k)) {
            let k = Arc::make_mut(k);
            if sounds(k) {
                k.sound = None;
                n += 1;
            }
            let before = k.elements.len();
            k.elements.retain(|e| !refers(e));
            n += before - k.elements.len();
            for e in k.elements.iter_mut().filter(|e| inside(e)) {
                if let ElementKind::Group { members } = &mut Arc::make_mut(e).kind {
                    n += strip_in(members, gone, depth + 1);
                }
            }
        }
    }
    n
}

/// Deletes `items` and `folders` from the Library and every use of the items from the movie.
pub(crate) fn remove(s: &mut Session, items: &[LibraryItem], folders: &[FolderId]) -> Value {
    let gone: HashSet<LibraryItem> = items.iter().copied().collect();
    let mut uses = 0;
    if !gone.is_empty() {
        for scene in &mut s.doc.scenes {
            if strip_needed(&scene.timeline, &gone) {
                uses += strip(&mut Arc::make_mut(scene).timeline, &gone);
            }
        }
        s.doc.library.retain(|x| !gone.contains(&LibraryItem::Symbol(x.id)));
        s.doc.bitmaps.retain(|x| !gone.contains(&LibraryItem::Bitmap(x.id)));
        s.doc.sounds.retain(|x| !gone.contains(&LibraryItem::Sound(x.id)));
        // A data table goes with the bindings that read it (ADR 0118): each counts as a use.
        if s.doc.data.tables.iter().any(|t| gone.contains(&LibraryItem::Data(t.id))) {
            let data = Arc::make_mut(&mut s.doc.data);
            data.tables.retain(|t| !gone.contains(&LibraryItem::Data(t.id)));
            let before = data.bindings.len();
            data.bindings.retain(|b| !gone.contains(&LibraryItem::Data(b.table)));
            uses += before - data.bindings.len();
        }
        for sym in &mut s.doc.library {
            if strip_needed(&sym.timeline, &gone) {
                uses += strip(&mut Arc::make_mut(sym).timeline, &gone);
            }
        }
        // The fill swatch may hold a deleted bitmap (picked with the Eyedropper).
        if let Some(Paint::Bitmap { bitmap, .. }) = &s.style.fill_paint
            && gone.contains(&LibraryItem::Bitmap(*bitmap))
        {
            s.style.fill_paint = None;
        }
    }
    let dead: HashSet<FolderId> = folders.iter().copied().collect();
    if !dead.is_empty() || s.doc.library_tree.placed.keys().any(|i| gone.contains(i)) {
        let t = Arc::make_mut(&mut s.doc.library_tree);
        t.placed.retain(|i, f| !gone.contains(i) && !dead.contains(f));
        t.folders.retain(|f| !dead.contains(&f.id));
        // (A data table keeps its own folder; one left in a deleted folder goes to the top.)
        if s.doc.data.tables.iter().any(|x| x.folder.is_some_and(|f| dead.contains(&f))) {
            for x in &mut Arc::make_mut(&mut s.doc.data).tables {
                if x.folder.is_some_and(|f| dead.contains(&f)) {
                    Arc::make_mut(x).folder = None;
                }
            }
        }
        // A folder whose parent went (it was named on its own) goes to the top level.
        let ids: HashSet<FolderId> = t.folders.iter().map(|f| f.id).collect();
        for f in &mut t.folders {
            if f.parent.is_some_and(|p| !ids.contains(&p)) {
                f.parent = None;
            }
        }
    }
    json!({"deleted": items.len(), "folders": folders.len(), "uses": uses})
}

fn strip_needed(tl: &Timeline, gone: &HashSet<LibraryItem>) -> bool {
    let mut any = false;
    anicraft_doc::library::visit_refs(tl, |i| any |= gone.contains(&i));
    any
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    let list = entries_of(s, p, "items")?;
    if list.is_empty() {
        return Err(EngineError::State("nothing to delete".into()));
    }
    let (items, folders) = deletion(s, &list);
    Ok(remove(s, &items, &folders))
}

fn unused(s: &mut Session, _: &Value) -> Result<Value> {
    let list: Vec<Value> = s.doc.unused_items().into_iter().map(|i| entry_json(LibraryEntry::Item(i))).collect();
    Ok(json!({"items": list}))
}

fn delete_unused(s: &mut Session, _: &Value) -> Result<Value> {
    let items = s.doc.unused_items();
    Ok(remove(s, &items, &[]))
}

fn set_smoothing(s: &mut Session, p: &Value) -> Result<Value> {
    let id = BitmapId(opt_u64(p, "bitmap")?.ok_or_else(|| EngineError::Param("param 'bitmap' is required".into()))?);
    let on = opt_bool(p, "on")?;
    let b = s.doc.bitmaps.iter_mut().find(|b| b.id == id).ok_or_else(|| EngineError::State(format!("no bitmap with id {}", id.0)))?;
    let on = on.unwrap_or(!b.smoothing);
    if b.smoothing != on {
        Arc::make_mut(b).smoothing = on;
    }
    Ok(json!({"bitmap": id.0, "smoothing": on}))
}

fn swap_symbol(s: &mut Session, p: &Value) -> Result<Value> {
    let to = SymbolId(opt_u64(p, "symbol")?.ok_or_else(|| EngineError::Param("param 'symbol' is required".into()))?);
    if s.doc.symbol(to).is_none() {
        return Err(EngineError::State(format!("no symbol with id {}", to.0)));
    }
    // Inside a symbol open for editing (ADR 0045), never swap in that symbol or one that holds it.
    if crate::editing::would_nest(s, to) {
        return Err(EngineError::State("a symbol can't be placed inside itself".into()));
    }
    let mut swapped = 0;
    for e in s.selected_elements_mut()? {
        if let ElementKind::Symbol { symbol, .. } = &mut e.kind {
            *symbol = to;
            swapped += 1;
        }
    }
    if swapped == 0 {
        return Err(EngineError::State("select a symbol instance to swap".into()));
    }
    Ok(json!({"swapped": swapped, "symbol": to.0}))
}

/// Swap Bitmap (ADR 0053), as Animate's Properties offer on a bitmap. A bitmap placed from the
/// Library is a rectangle of the bitmap's size filled with it: it keeps its transform (so its
/// top-left corner stays put) and becomes the new bitmap's size, and its name follows when it was
/// the old bitmap's. Any other shape filled with a bitmap keeps its outline and fill transform.
fn swap_bitmap(s: &mut Session, p: &Value) -> Result<Value> {
    let to = BitmapId(opt_u64(p, "bitmap")?.ok_or_else(|| EngineError::Param("param 'bitmap' is required".into()))?);
    if s.doc.bitmap(to).is_none() {
        return Err(EngineError::State(format!("no bitmap with id {}", to.0)));
    }
    let sizes: std::collections::HashMap<BitmapId, (String, f32, f32)> = s.doc.bitmaps.iter().map(|b| (b.id, (b.name.clone(), b.width as f32, b.height as f32))).collect();
    let mut swapped = 0;
    for e in s.selected_elements_mut()? {
        if swap_bitmap_of(e, to, &sizes) {
            swapped += 1;
        }
    }
    if swapped == 0 {
        return Err(EngineError::State("select a bitmap, or a shape filled with one, to swap".into()));
    }
    Ok(json!({"swapped": swapped, "bitmap": to.0}))
}

/// Makes a bitmap-filled shape show bitmap `to` (Swap Bitmap, and Find and Replace, ADR 0058):
/// a placed bitmap (a rectangle of the old bitmap's size, filled once at the origin) takes the
/// new one's size and, when it had the old one's name, its name; any other shape keeps its
/// outline and fill transform. `sizes` are every bitmap's name, width and height. False when `e`
/// isn't filled with a bitmap.
pub(crate) fn swap_bitmap_of(e: &mut anicraft_doc::Element, to: BitmapId, sizes: &std::collections::HashMap<BitmapId, (String, f32, f32)>) -> bool {
    let ElementKind::Shape(sh) = &mut e.kind else { return false };
    let Some(Paint::Bitmap { bitmap, repeat, matrix }) = &mut sh.fill else { return false };
    let old = *bitmap;
    *bitmap = to;
    if old == to {
        return true;
    }
    if let (Some((name, w, h)), Some(new)) = (sizes.get(&old), sizes.get(&to))
        && !*repeat
        && *matrix == anicraft_geom::Affine::IDENTITY
        && *sh.path == anicraft_geom::Path::rect(0.0, 0.0, *w, *h)
    {
        sh.path = Arc::new(anicraft_geom::Path::rect(0.0, 0.0, new.1, new.2));
        if e.name == *name {
            e.name.clone_from(&new.0);
        }
    }
    true
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "place_tests.rs"]
mod place_tests;
