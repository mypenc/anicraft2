use anicraft_mesh3d::{Mesh,V3};
use egui::{Context,Id,Key,Modifiers,Pos2,Sense,Shape,Stroke,vec2};

#[derive(Clone)]
struct View {
    open: bool,
    hover: bool,
    mesh: Mesh,
    yaw: f32,
    pitch: f32,
    soft: bool,
    radius: f32,
    op: Option<(Key,Mesh,Pos2)>, //modal G or S
    axis: Option<usize>,
    name: String,
    scene: bool,
    mode: u8, //1 vert, 2 edge, 3 face
    hist: Vec<Mesh>,
    bevel: f32,
    xray: bool,
    snap: bool,
    cutting: bool,
    looping: bool,
    zoom: f32,
}

impl View {
    fn mark(&mut self) {
        if self.hist.len()>=50 { self.hist.remove(0); }
        self.hist.push(self.mesh.clone());
    }
}

fn load(ctx: &Context) -> View {
    ctx.data_mut(|d| d.get_temp(Id::new("mesh3d"))).unwrap_or_else(|| View{open: false, hover: false, mesh: Mesh::cube(), yaw: 0.6, pitch: 0.5, soft: false, radius: 2.0, op: None, axis: None, name: "Mesh".into(), scene: false, mode: 1, hist: Vec::new(), bevel: 0.2, xray: false, snap: false, cutting: false, looping: false, zoom: 1.0})
}
fn save(ctx: &Context,v: View) {
    ctx.data_mut(|d| d.insert_temp(Id::new("mesh3d"),v));
}
fn hit(ctx: &Context,m: Modifiers,k: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(m,k))
}

/// Set by `--open mesh3d|uv3d` (screenshot runs): the window to show at start.
pub static DEMO: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Sample 3D work for screenshot runs.
pub fn demo(app: &mut crate::app::App,which: &str) {
    use anicraft_mesh3d::scene::{Obj,Scene};
    use serde_json::json;
    if which=="mesh3d" {
        DEMO.store(1,std::sync::atomic::Ordering::Relaxed);
        return;
    }
    let mut cube = Mesh::cube();
    cube.sel.fill(true);
    cube.bevel_edges(0.25);
    let mut save = |app: &mut crate::app::App,name: &str,mesh: Mesh,color: [u8;3]| {
        let obj = Obj{name: name.into(), mesh, color: Some(color), ink: Some(2.5), ..Default::default()};
        let scene = Scene{objs: vec![obj], ..Default::default()};
        app.run("library.save_3d",json!({"name": name, "flat": true, "scene": scene})).and_then(|v| v["symbol"].as_u64())
    };
    if which=="scene3d" {
        let art = app.run("library.new_symbol",json!({"name": "Hero card"})).and_then(|v| v["symbol"].as_u64());
        app.run("draw.ellipse",json!({"x": -90, "y": -130, "w": 180, "h": 180, "fill": "#f2c14e", "stroke": "#1b2a4a", "stroke_width": 6, "object": false}));
        app.run("draw.rect",json!({"x": -60, "y": 50, "w": 120, "h": 110, "fill": "#e8553b", "stroke": "#1b2a4a", "stroke_width": 6, "object": false}));
        app.run("symbol.exit",json!({}));
        let floor = Obj{name: "floor".into(), mesh: Mesh::quad(9.0,7.0), pose: anicraft_mesh3d::scene::Pose{pos: [0.0,-2.1,0.0], rot: [-90.0,0.0,0.0], ..Default::default()}, color: Some([120,110,170]), ..Default::default()};
        let block = |x: f32,z: f32,color| Obj{name: "box".into(), mesh: cube.clone(), pose: anicraft_mesh3d::scene::Pose{pos: [x,-1.1,z], ..Default::default()}, color: Some(color), ..Default::default()};
        let mut scene = Scene{objs: vec![floor,block(-2.2,0.5,[242,158,77]),block(2.0,-1.5,[90,190,230])], ..Default::default()};
        scene.cam.insert(0,anicraft_mesh3d::scene::Pose{rot: [18.0,28.0,0.0], ..Default::default()});
        let made = app.run("library.save_3d",json!({"name": "Shot", "flat": false, "scene": scene})).and_then(|v| v["symbol"].as_u64());
        if let (Some(id),Some(art)) = (made,art) {
            app.run("library.add_plane",json!({"graphic": art, "target": id}));
            app.run("library.place",json!({"symbol": id, "x": 640, "y": 360}));
        }
    } else if which=="meshstage" {
        let a = save(app,"Bevel box",cube,[242,158,77]);
        let b = save(app,"Toon ball",Mesh::sphere(),[90,190,230]);
        let c = save(app,"Toon cone",Mesh::cone(),[150,210,110]);
        for (id,x) in [(b,300),(c,980),(a,640)] {
            if let Some(id) = id { app.run("library.place",json!({"symbol": id, "x": x, "y": 360})); }
        }
    } else {
        DEMO.store(2,std::sync::atomic::Ordering::Relaxed);
        let id = save(app,"Crate",Mesh::cube(),[240,240,240]);
        let skin = app.run("library.new_symbol",json!({"name": "Skin"})).and_then(|v| v["symbol"].as_u64());
        for (x,y,w,h,fill) in [(0,0,256,256,"#f2c14e"),(24,24,208,208,"#e8553b"),(96,96,64,64,"#1b2a4a")] {
            app.run("draw.rect",json!({"x": x, "y": y, "w": w, "h": h, "fill": fill, "object": false}));
        }
        app.run("edit.deselect",json!({}));
        if let (Some(id),Some(skin)) = (id,skin) { app.run("library.set_material",json!({"symbol": id, "tex": {"Graphic": skin}})); }
    }
}

// runs before app shortcuts so the hovered viewport wins
pub fn keys(ctx: &Context) {
    let mut v = load(ctx);
    if DEMO.compare_exchange(1,0,std::sync::atomic::Ordering::Relaxed,std::sync::atomic::Ordering::Relaxed).is_ok() {
        v.open = true;
        v.mesh.sel.fill(true);
        v.mesh.bevel_edges(0.25);
    }
    if hit(ctx,Modifiers::COMMAND|Modifiers::ALT,Key::Num3) { v.open = !v.open; }
    if v.open && (v.hover || v.op.is_some()) && !ctx.egui_wants_keyboard_input() {
        if hit(ctx,Modifiers::COMMAND,Key::Plus) || hit(ctx,Modifiers::COMMAND,Key::Equals) { v.mesh.grow(); }
        if hit(ctx,Modifiers::COMMAND,Key::Minus) { v.mesh.shrink(); }
        let none = Modifiers::NONE;
        if v.op.is_none() {
            if hit(ctx,Modifiers::COMMAND,Key::Z) && let Some(m) = v.hist.pop() { v.mesh = m; }
            if hit(ctx,none,Key::E) {
                v.mark();
                v.mesh.extrude(0.5);
            }
            if hit(ctx,Modifiers::COMMAND|Modifiers::SHIFT,Key::B) {
                v.mark();
                v.mesh.bevel_verts(v.bevel);
            }
            if hit(ctx,Modifiers::COMMAND,Key::B) {
                v.mark();
                v.mesh.bevel_edges(v.bevel);
            }
            if hit(ctx,none,Key::B) { //face bevel
                v.mark();
                v.mesh.extrude(0.2);
                v.mesh.scale([0.75;3],0.0);
            }
            if hit(ctx,none,Key::Delete) {
                v.mark();
                v.mesh.delete();
            }
        }
        for (n,k) in [(1,Key::Num1),(2,Key::Num2),(3,Key::Num3)] {
            if hit(ctx,none,k) { v.mode = n; }
        }
        for k in [Key::G,Key::S,Key::R] {
            if hit(ctx,none,k) && v.op.is_none() && let Some(p) = ctx.pointer_latest_pos() {
                v.mark();
                v.op = Some((k,v.mesh.clone(),p));
                v.axis = None;
            }
        }
        for (a,k) in [Key::X,Key::Y,Key::Z].into_iter().enumerate() {
            if hit(ctx,none,k) { v.axis = Some(a); }
        }
        if hit(ctx,none,Key::O) { v.soft = !v.soft; }
        if hit(ctx,Modifiers::ALT,Key::Z) { v.xray = !v.xray; }
        if hit(ctx,Modifiers::COMMAND,Key::R) { v.cutting = !v.cutting; }
        if hit(ctx,Modifiers::SHIFT,Key::Tab) { v.snap = !v.snap; }
        if v.op.is_none() && hit(ctx,Modifiers::SHIFT,Key::M) { v.mark(); v.mesh.merge_selected(); }
        if hit(ctx,none,Key::A) {
            let all = !v.mesh.sel.iter().all(|s| *s);
            v.mesh.sel.fill(all);
        }
        if hit(ctx,none,Key::M) && v.op.is_none() { v.mark(); v.mesh.mirror(v.axis.unwrap_or(0)); }
        if hit(ctx,none,Key::Escape) && let Some((_,base,_)) = v.op.take() { v.mesh = base; }
    }
    save(ctx,v);
}

// a file named beside the model; never follows a path out of its folder
#[cfg(not(target_arch = "wasm32"))]
fn beside(model: &std::path::Path,name: &str) -> Option<Vec<u8>> {
    let file = model.parent()?.join(std::path::Path::new(name.trim()).file_name()?);
    if !std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len()<16_000_000) { return None; }
    std::fs::read(file).ok()
}

// the first diffuse map of the OBJ's material library
#[cfg(not(target_arch = "wasm32"))]
fn obj_texture(model: &std::path::Path,obj: &str) -> Option<Vec<u8>> {
    let lib = obj.lines().find_map(|l| l.strip_prefix("mtllib "))?;
    let mtl = String::from_utf8(beside(model,lib)?).ok()?;
    let map = mtl.lines().find_map(|l| l.trim().strip_prefix("map_Kd "))?;
    beside(model,map.split_whitespace().last()?)
}

fn ease_row(app: &mut crate::app::App,ui: &mut egui::Ui,symbol: u64,object: Option<usize>,ease: Option<[u8;2]>) {
    use anicraft_mesh3d::scene::curve;
    let label = |e: Option<[u8;2]>| e.and_then(curve).map_or("Linear".to_string(),|(f,d)| format!("{f:?} {d:?}"));
    ui.push_id(("ease",object),|ui| {
        egui::ComboBox::from_id_salt("curve").selected_text(format!("Ease: {}",label(ease))).show_ui(ui,|ui| {
            let all = std::iter::once(None).chain((0..9).flat_map(|f| (0..3).map(move |d| Some([f,d]))));
            for choice in all {
                if ui.selectable_label(choice==ease,label(choice)).clicked() {
                    app.run("library.set_ease",serde_json::json!({"symbol": symbol, "object": object, "frame": app.s.frame, "ease": choice}));
                }
            }
        });
    });
}

// position, turn and size of an object or the camera, with a key button
fn pose_rows(app: &mut crate::app::App,ui: &mut egui::Ui,symbol: u64,object: Option<usize>,name: &str,mut pose: anicraft_mesh3d::scene::Pose) {
    ui.push_id(("pose",object),|ui| {
        let mut changed = false;
        let mut key = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            key = ui.button("\u{25C6}").on_hover_text("Key at this frame").clicked();
            for (label,values,speed) in [("pos",&mut pose.pos,0.05),("rot",&mut pose.rot,1.0)] {
                for (axis,v) in ["x","y","z"].iter().zip(values) {
                    changed |= ui.add(egui::DragValue::new(v).speed(speed).prefix(format!("{label} {axis} "))).changed();
                }
            }
            if object.is_some() {
                changed |= ui.add(egui::DragValue::new(&mut pose.scale).speed(0.02).prefix("size ")).changed();
            }
        });
        if changed || key {
            app.run("library.set_pose",serde_json::json!({"symbol": symbol, "object": object, "pose": pose, "frame": app.s.frame, "key": key}));
        }
    });
}

/// The meshD / threeD material rows in Properties.
pub fn material_rows(app: &mut crate::app::App,ui: &mut egui::Ui,symbol: u64) {
    use anicraft_mesh3d::scene::{TOON,Tex};
    let Some(item) = app.s.doc.library_tree.items3d.get(&symbol) else {
        if ui.button("Make 3D plane").on_hover_text("A new threeD item showing this animation on a flat card").clicked()
            && let Some(made) = app.run("library.add_plane",serde_json::json!({"graphic": symbol}))
        {
            app.run("library.place",serde_json::json!({"symbol": made["symbol"], "x": app.s.doc.stage.width/2, "y": app.s.doc.stage.height/2}));
        }
        return;
    };
    let objs: Vec<_> = item.scene.objs.iter().map(|o| (o.name.clone(),o.tex,o.color.unwrap_or(TOON),o.glow.unwrap_or(1.0),o.ink.unwrap_or(1.5))).collect();
    let mut choices: Vec<(Option<Tex>,String)> = vec![(None,"Colour only".into())];
    choices.extend(app.s.doc.bitmaps.iter().map(|b| (Some(Tex::Bitmap(b.id.0)),format!("Bitmap: {}",b.name))));
    choices.extend(app.s.doc.library.iter().filter(|s| !app.s.doc.library_tree.items3d.contains_key(&s.id.0)).map(|s| (Some(Tex::Graphic(s.id.0)),format!("Graphic: {}",s.name))));
    let poses: Vec<_> = item.scene.objs.iter().map(|o| anicraft_mesh3d::scene::pose_at(&o.keys,app.s.frame).unwrap_or(o.pose)).collect();
    let camera = anicraft_mesh3d::scene::pose_at(&item.scene.cam,app.s.frame).unwrap_or(anicraft_mesh3d::scene::Pose{rot: [25.0,30.0,0.0], ..Default::default()});
    // the key each row's ease belongs to: the one at or before this frame
    let at = app.s.frame;
    let segment = |k: &anicraft_mesh3d::scene::Keys| k.range(..=at).next_back().map(|(_,p)| p.ease);
    let camera_ease = segment(&item.scene.cam);
    let eases: Vec<_> = item.scene.objs.iter().map(|o| segment(&o.keys)).collect();
    let speakers: Vec<_> = item.scene.objs.iter().enumerate().filter(|o| o.1.sound.is_some()).map(|(i,o)| (i,o.name.clone(),o.volume.unwrap_or(1.0),o.looping)).collect();
    pose_rows(app,ui,symbol,None,"Camera",camera);
    if let Some(ease) = camera_ease { ease_row(app,ui,symbol,None,ease); }
    for (i,pose) in poses.into_iter().enumerate() {
        pose_rows(app,ui,symbol,Some(i),objs.get(i).map_or("",|o| o.0.as_str()),pose);
        if let Some(Some(ease)) = eases.get(i) { ease_row(app,ui,symbol,Some(i),*ease); }
    }
    for (i,name,mut volume,mut looping) in speakers {
        ui.push_id(("speaker",i),|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(name);
                let v = ui.add(egui::DragValue::new(&mut volume).range(0.0..=1.0).speed(0.01).prefix("volume "));
                let l = ui.checkbox(&mut looping,"loop");
                if v.changed() || l.changed() {
                    app.run("library.set_speaker",serde_json::json!({"symbol": symbol, "object": i, "volume": volume, "loop": looping}));
                }
            });
        });
    }
    let sounds: Vec<(u64,String)> = app.s.doc.sounds.iter().map(|s| (s.id.0,s.name.clone())).collect();
    egui::ComboBox::from_id_salt("add_speaker").selected_text("+ soundD").show_ui(ui,|ui| {
        if sounds.is_empty() { ui.label("Import a sound into the library first"); }
        for (sound,name) in sounds {
            if ui.button(name).clicked() { app.run("library.add_speaker",serde_json::json!({"sound": sound, "target": symbol})); }
        }
    });
    let art: Vec<(u64,String)> = app.s.doc.library.iter().filter(|s| s.id.0!=symbol && !app.s.doc.library_tree.items3d.contains_key(&s.id.0)).map(|s| (s.id.0,s.name.clone())).collect();
    egui::ComboBox::from_id_salt("add_plane").selected_text("+ 2D plane").show_ui(ui,|ui| {
        for (graphic,name) in art {
            if ui.button(name).clicked() { app.run("library.add_plane",serde_json::json!({"graphic": graphic, "target": symbol})); }
        }
    });
    let Some(item) = app.s.doc.library_tree.items3d.get(&symbol) else { return };
    ui.label(if item.flat { "meshD: toon emission material" } else { "threeD: toon emission materials" });
    let mut change = None;
    let silent: Vec<bool> = app.s.doc.library_tree.items3d.get(&symbol).map(|item| item.scene.objs.iter().map(|o| o.sound.is_none()).collect()).unwrap_or_default();
    for (i,(name,tex,mut color,mut glow,mut ink)) in objs.into_iter().enumerate().filter(|o| silent.get(o.0)!=Some(&false)) {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            let current = choices.iter().find(|c| c.0==tex).map_or("Missing",|c| c.1.as_str());
            egui::ComboBox::from_id_salt(("mesh_tex",i)).selected_text(current).show_ui(ui,|ui| {
                for (value,label) in &choices {
                    if ui.selectable_label(*value==tex,label).clicked() && *value!=tex {
                        change = Some(serde_json::json!({"symbol": symbol, "object": i, "tex": value}));
                    }
                }
            });
            if ui.color_edit_button_srgb(&mut color).changed() {
                change = Some(serde_json::json!({"symbol": symbol, "object": i, "color": color}));
            }
            let r = ui.add(egui::DragValue::new(&mut glow).range(0.0..=4.0).speed(0.02).prefix("emission "));
            if r.changed() {
                change = Some(serde_json::json!({"symbol": symbol, "object": i, "glow": glow}));
            }
            let r = ui.add(egui::DragValue::new(&mut ink).range(0.0..=16.0).speed(0.05).prefix("ink "));
            if r.changed() {
                change = Some(serde_json::json!({"symbol": symbol, "object": i, "ink": ink}));
            }
        });
    }
    if let Some(p) = change { app.run("library.set_material",p); }
}

#[derive(Clone,Copy)]
enum Glyph { Cube,Sphere,Cone,Cylinder,Vert,Edge,Face,Xray,Snap,Soft,Cut,Loop,Extrude,Bevel,Chamfer,Merge,Weld,Mirror,Delete,Undo,Import,Export,Save,Scene,Close }

// line drawings on a unit square
fn strokes(g: Glyph) -> &'static [&'static [(f32,f32)]] {
    match g {
        Glyph::Cube => &[&[(0.1,0.3),(0.65,0.3),(0.65,0.9),(0.1,0.9),(0.1,0.3),(0.35,0.1),(0.9,0.1),(0.9,0.7),(0.65,0.9)],&[(0.65,0.3),(0.9,0.1)]],
        Glyph::Sphere => &[&[(0.5,0.05),(0.82,0.18),(0.95,0.5),(0.82,0.82),(0.5,0.95),(0.18,0.82),(0.05,0.5),(0.18,0.18),(0.5,0.05)],&[(0.05,0.5),(0.3,0.66),(0.7,0.66),(0.95,0.5)]],
        Glyph::Cone => &[&[(0.5,0.05),(0.92,0.8),(0.5,0.95),(0.08,0.8),(0.5,0.05)]],
        Glyph::Cylinder => &[&[(0.15,0.2),(0.5,0.05),(0.85,0.2),(0.5,0.35),(0.15,0.2),(0.15,0.8),(0.5,0.95),(0.85,0.8),(0.85,0.2)]],
        Glyph::Vert => &[&[(0.15,0.85),(0.5,0.15),(0.85,0.85)],&[(0.42,0.1),(0.58,0.1),(0.58,0.24),(0.42,0.24),(0.42,0.1)]],
        Glyph::Edge => &[&[(0.15,0.85),(0.85,0.15)],&[(0.08,0.78),(0.22,0.92)],&[(0.78,0.08),(0.92,0.22)]],
        Glyph::Face => &[&[(0.15,0.15),(0.85,0.15),(0.85,0.85),(0.15,0.85),(0.15,0.15)],&[(0.15,0.55),(0.55,0.15)],&[(0.15,0.85),(0.85,0.15)],&[(0.45,0.85),(0.85,0.45)]],
        Glyph::Xray => &[&[(0.05,0.3),(0.6,0.3),(0.6,0.9),(0.05,0.9),(0.05,0.3)],&[(0.4,0.1),(0.95,0.1),(0.95,0.7),(0.4,0.7),(0.4,0.1)]],
        Glyph::Snap => &[&[(0.2,0.1),(0.2,0.6),(0.35,0.85),(0.65,0.85),(0.8,0.6),(0.8,0.1)],&[(0.08,0.3),(0.32,0.3)],&[(0.68,0.3),(0.92,0.3)]],
        Glyph::Soft => &[&[(0.05,0.85),(0.3,0.75),(0.5,0.15),(0.7,0.75),(0.95,0.85)]],
        Glyph::Cut => &[&[(0.1,0.15),(0.9,0.15),(0.9,0.85),(0.1,0.85),(0.1,0.15)],&[(0.5,0.02),(0.5,0.98)]],
        Glyph::Loop => &[&[(0.5,0.1),(0.9,0.5),(0.5,0.9),(0.1,0.5),(0.5,0.1)],&[(0.35,0.5),(0.65,0.5)]],
        Glyph::Extrude => &[&[(0.15,0.55),(0.15,0.9),(0.85,0.9),(0.85,0.55)],&[(0.5,0.75),(0.5,0.1),(0.3,0.3)],&[(0.5,0.1),(0.7,0.3)]],
        Glyph::Bevel => &[&[(0.1,0.9),(0.1,0.4),(0.4,0.1),(0.9,0.1)]],
        Glyph::Chamfer => &[&[(0.1,0.9),(0.1,0.45),(0.45,0.1),(0.9,0.1)],&[(0.17,0.17),(0.27,0.27)]],
        Glyph::Merge => &[&[(0.1,0.1),(0.5,0.5),(0.1,0.9)],&[(0.9,0.5),(0.5,0.5),(0.7,0.3)],&[(0.5,0.5),(0.7,0.7)]],
        Glyph::Weld => &[&[(0.05,0.5),(0.4,0.5),(0.25,0.35)],&[(0.4,0.5),(0.25,0.65)],&[(0.95,0.5),(0.6,0.5),(0.75,0.35)],&[(0.6,0.5),(0.75,0.65)]],
        Glyph::Mirror => &[&[(0.5,0.05),(0.5,0.95)],&[(0.35,0.2),(0.05,0.8),(0.35,0.8),(0.35,0.2)],&[(0.65,0.2),(0.95,0.8),(0.65,0.8),(0.65,0.2)]],
        Glyph::Delete => &[&[(0.2,0.25),(0.3,0.95),(0.7,0.95),(0.8,0.25)],&[(0.1,0.22),(0.9,0.22)],&[(0.38,0.08),(0.62,0.08)]],
        Glyph::Undo => &[&[(0.35,0.1),(0.1,0.35),(0.35,0.6)],&[(0.1,0.35),(0.65,0.35),(0.9,0.6),(0.7,0.9),(0.4,0.9)]],
        Glyph::Import => &[&[(0.5,0.05),(0.5,0.65),(0.28,0.43)],&[(0.5,0.65),(0.72,0.43)],&[(0.1,0.7),(0.1,0.95),(0.9,0.95),(0.9,0.7)]],
        Glyph::Export => &[&[(0.5,0.65),(0.5,0.05),(0.28,0.27)],&[(0.5,0.05),(0.72,0.27)],&[(0.1,0.7),(0.1,0.95),(0.9,0.95),(0.9,0.7)]],
        Glyph::Save => &[&[(0.1,0.1),(0.75,0.1),(0.9,0.25),(0.9,0.9),(0.1,0.9),(0.1,0.1)],&[(0.3,0.9),(0.3,0.55),(0.7,0.55),(0.7,0.9)]],
        Glyph::Scene => &[&[(0.05,0.25),(0.65,0.25),(0.65,0.8),(0.05,0.8),(0.05,0.25)],&[(0.65,0.45),(0.95,0.25),(0.95,0.8),(0.65,0.6)]],
        Glyph::Close => &[&[(0.15,0.15),(0.85,0.85)],&[(0.85,0.15),(0.15,0.85)]],
    }
}

fn tool(ui: &mut egui::Ui,g: Glyph,on: bool,tip: &str) -> bool {
    let (rect,res) = ui.allocate_exact_size(vec2(28.0,28.0),Sense::click());
    let vis = ui.visuals();
    let back = if on { vis.selection.bg_fill } else if res.hovered() { vis.widgets.hovered.bg_fill } else { vis.widgets.inactive.bg_fill };
    ui.painter().rect_filled(rect,4.0,back);
    let art = rect.shrink(6.0);
    for line in strokes(g) {
        ui.painter().add(Shape::line(line.iter().map(|p| art.min+vec2(p.0,p.1)*art.width()).collect(),Stroke::new(1.5,vis.text_color())));
    }
    res.on_hover_text(tip).clicked()
}

fn to_segment(p: Pos2,a: Pos2,b: Pos2) -> f32 {
    let d = b-a;
    let t = ((p-a).dot(d)/d.length_sq().max(1e-6)).clamp(0.0,1.0);
    p.distance(a+d*t)
}

// whether some nearer face covers the vertex on screen
fn hidden(mesh: &Mesh,pts: &[Pos2],depth: &[f32],v: usize) -> bool {
    mesh.faces.iter().filter(|f| !f.contains(&v)).any(|f| (1..f.len()-1).any(|k| {
        let (a,b,c) = (f[0],f[k],f[k+1]);
        let (u,w,p) = (pts[b]-pts[a],pts[c]-pts[a],pts[v]-pts[a]);
        let area = u.x*w.y-u.y*w.x;
        if area.abs()<1e-3 { return false; }
        let (s,t) = ((p.x*w.y-p.y*w.x)/area,(u.x*p.y-u.y*p.x)/area);
        s>=0.0 && t>=0.0 && s+t<=1.0 && depth[a]+(depth[b]-depth[a])*s+(depth[c]-depth[a])*t>depth[v]+1e-3
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn import(app: &mut crate::app::App,v: &mut View) {
    let Some(path) = rfd::FileDialog::new().add_filter("3D model",&["obj","gltf","glb","fbx"]).pick_file() else { return };
    if !std::fs::metadata(&path).is_ok_and(|m| m.len()<32_000_000) { return; }
    let format = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("Mesh").to_string();
    let made = if format=="obj" {
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let texture = obj_texture(&path,&text).map(|d| anicraft_engine::doc::base64_encode(&d));
        app.run("library.import_obj",serde_json::json!({"name": name, "obj": text, "texture": texture}))
    } else {
        let Ok(data) = std::fs::read(&path) else { return };
        // images and buffers lying beside the model
        let mut files = serde_json::Map::new();
        let mut total = 0;
        for f in path.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().take(2_000) {
            let file = f.file_name().to_string_lossy().into_owned();
            let kind = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if !["bin","png","jpg","jpeg","bmp","webp"].contains(&kind.as_str()) { continue; }
            let size = f.metadata().map_or(u64::MAX,|m| m.len());
            // only what the model names
            if size<16_000_000 && total+size<64_000_000 && data.windows(file.len()).any(|w| w==file.as_bytes()) && let Ok(bytes) = std::fs::read(f.path()) {
                total += size;
                files.insert(file,anicraft_engine::doc::base64_encode(&bytes).into());
            }
        }
        app.run("library.import_model",serde_json::json!({"name": name, "format": format, "data": anicraft_engine::doc::base64_encode(&data), "files": files}))
    };
    let item = made.and_then(|m| m["symbol"].as_u64()).and_then(|id| app.s.doc.library_tree.items3d.get(&id));
    if let Some(mesh) = item.and_then(|i| i.scene.objs.first()).map(|o| o.mesh.clone()).and_then(Mesh::checked) {
        v.mark();
        v.mesh = mesh;
        v.name = name;
        v.op = None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn export(v: &View) {
    let Some(path) = rfd::FileDialog::new().add_filter("glTF binary",&["glb"]).add_filter("Wavefront OBJ",&["obj"]).set_file_name(format!("{}.glb",v.name)).save_file() else { return };
    let data = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("obj")) {
        Some(v.mesh.to_obj().into_bytes())
    } else {
        anicraft_engine::mesh_io::write_glb(&v.name,&v.mesh).ok()
    };
    if let Some(data) = data && let Err(e) = std::fs::write(&path,data) { eprintln!("export failed: {e}"); }
}

fn toolbar(app: &mut crate::app::App,ui: &mut egui::Ui,v: &mut View) {
    for (g,make,tip) in [(Glyph::Cube,Mesh::cube as fn() -> Mesh,"Add cube"),(Glyph::Sphere,Mesh::sphere,"Add sphere"),(Glyph::Cone,Mesh::cone,"Add cone"),(Glyph::Cylinder,Mesh::cylinder,"Add cylinder")] {
        if tool(ui,g,false,tip) { v.mark(); v.mesh = make(); v.op = None; }
    }
    ui.separator();
    for (n,g,tip) in [(1,Glyph::Vert,"Vertex mode (1)"),(2,Glyph::Edge,"Edge mode (2)"),(3,Glyph::Face,"Face mode (3)")] {
        if tool(ui,g,v.mode==n,tip) { v.mode = n; }
    }
    ui.separator();
    if tool(ui,Glyph::Xray,v.xray,"X-ray (Alt+Z)") { v.xray = !v.xray; }
    if tool(ui,Glyph::Snap,v.snap,"Snap to vertex while moving (Shift+Tab)") { v.snap = !v.snap; }
    if tool(ui,Glyph::Soft,v.soft,"Proportional editing (O)") { v.soft = !v.soft; }
    if tool(ui,Glyph::Loop,v.looping,"Loop select (Alt+click)") { v.looping = !v.looping; }
    if tool(ui,Glyph::Cut,v.cutting,"Loop cut (Ctrl+R): click an edge") { v.cutting = !v.cutting; }
    ui.separator();
    if tool(ui,Glyph::Extrude,false,"Extrude (E)") { v.mark(); v.mesh.extrude(0.5); }
    if tool(ui,Glyph::Bevel,false,"Bevel edges (Ctrl+B)") { v.mark(); v.mesh.bevel_edges(v.bevel); }
    if tool(ui,Glyph::Chamfer,false,"Bevel vertices (Ctrl+Shift+B)") { v.mark(); v.mesh.bevel_verts(v.bevel); }
    ui.add(egui::DragValue::new(&mut v.bevel).range(0.01..=1.0).speed(0.01)).on_hover_text("Bevel width");
    if tool(ui,Glyph::Merge,false,"Merge selected at centre (Shift+M)") { v.mark(); v.mesh.merge_selected(); }
    if tool(ui,Glyph::Weld,false,"Merge by distance") { v.mark(); v.mesh.merge_by_distance(0.05); }
    if tool(ui,Glyph::Mirror,false,"Mirror (M)") { v.mark(); v.mesh.mirror(v.axis.unwrap_or(0)); }
    if tool(ui,Glyph::Delete,false,"Delete (Del)") { v.mark(); v.mesh.delete(); }
    if tool(ui,Glyph::Undo,false,"Undo (Ctrl+Z)") && let Some(m) = v.hist.pop() { v.mesh = m; v.op = None; }
    ui.separator();
    #[cfg(not(target_arch = "wasm32"))]
    if tool(ui,Glyph::Import,false,"Import OBJ, glTF or FBX") { import(app,v); }
    #[cfg(not(target_arch = "wasm32"))]
    if tool(ui,Glyph::Export,false,"Export as glTF or OBJ") { export(v); }
    ui.add(egui::TextEdit::singleline(&mut v.name).desired_width(90.0));
    if tool(ui,Glyph::Save,false,"Save as meshD") {
        let obj = anicraft_mesh3d::scene::Obj{name: v.name.clone(), mesh: v.mesh.clone(), ..Default::default()};
        let scene = anicraft_mesh3d::scene::Scene{objs: vec![obj], ..Default::default()};
        app.run("library.save_3d",serde_json::json!({"name": v.name, "flat": true, "scene": scene}));
    }
    if tool(ui,Glyph::Scene,v.scene,"3D scene: keys and camera") { v.scene = !v.scene; }
    let meshes: Vec<String> = app.s.doc.library_tree.meshes.keys().cloned().collect();
    if !meshes.is_empty() {
        egui::ComboBox::from_id_salt("mesh_open").width(60.0).selected_text("Open").show_ui(ui,|ui| {
            for name in meshes {
                if ui.button(&name).clicked() && let Some(m) = app.s.doc.library_tree.meshes.get(&name).cloned().and_then(Mesh::checked) {
                    v.mesh = m;
                    v.name = name;
                    v.op = None;
                }
            }
        });
    }
    if tool(ui,Glyph::Close,false,"Back to the stage (Ctrl+Alt+3)") { v.open = false; v.hover = false; v.op = None; }
}

/// Draws the mesh editor in place of the stage while it is on.
pub fn viewport(app: &mut crate::app::App,ui: &mut egui::Ui) -> bool {
    let ctx = ui.ctx().clone();
    let mut v = load(&ctx);
    let area = ui.max_rect();
    if !v.open {
        egui::Area::new(Id::new("mesh_toggle")).order(egui::Order::Foreground).fixed_pos(area.right_top()+vec2(-42.0,8.0)).show(&ctx,|ui| {
            if tool(ui,Glyph::Cube,false,"Edit 3D mesh (Ctrl+Alt+3)") { v.open = true; }
        });
        save(&ctx,v);
        return false;
    }
    let res = ui.allocate_rect(area,Sense::click_and_drag());
    let paint = ui.painter_at(area);
    let vis = ui.visuals().clone();
    paint.rect_filled(area,0.0,vis.extreme_bg_color);
    v.hover = res.hovered();
    // a plain drag orbits too, so it works by touch
    if res.dragged() && v.op.is_none() {
        v.yaw += res.drag_delta().x*0.01;
        v.pitch = (v.pitch+res.drag_delta().y*0.01).clamp(-1.5,1.5);
    }
    if v.hover {
        let scroll = ctx.input(|i| i.smooth_scroll_delta().y);
        v.zoom = (v.zoom*(1.0+scroll*0.002)).clamp(0.2,8.0);
    }
    let (sy,cy) = v.yaw.sin_cos();
    let (sp,cp) = v.pitch.sin_cos();
    let right = [cy,0.0,sy];
    let up = [sy*sp,cp,-cy*sp];
    let fwd = [-sy*cp,sp,cy*cp];
    let dot = |a: V3,b: V3| a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
    let zoom = area.height()/6.0*v.zoom;
    let mid = area.center();
    let screen = |p: V3| mid+vec2(dot(p,right),-dot(p,up))*zoom*anicraft_mesh3d::render::lens(dot(p,fwd));
    for i in -5..=5 {
        let t = i as f32;
        let grid = Stroke::new(1.0,vis.weak_text_color().gamma_multiply(0.35));
        let red = Stroke::new(1.0,egui::Color32::from_rgb(170,60,70));
        let blue = Stroke::new(1.0,egui::Color32::from_rgb(60,90,180));
        paint.line_segment([screen([t,-1.0,-5.0]),screen([t,-1.0,5.0])],if i==0 { blue } else { grid });
        paint.line_segment([screen([-5.0,-1.0,t]),screen([5.0,-1.0,t])],if i==0 { red } else { grid });
    }
    if let Some((k,base,from)) = &v.op && let Some(p) = ctx.pointer_latest_pos() {
        let mut m = base.clone();
        let d = (p-*from)/zoom;
        let lock = |a: usize| v.axis.is_none_or(|x| x==a);
        let radius = if v.soft { v.radius } else { 0.0 };
        if *k==Key::G {
            let mut by = [0,1,2].map(|a| if lock(a) { right[a]*d.x-up[a]*d.y } else { 0.0 });
            if v.snap {
                // the selected vertex that was nearest the pointer lands on the one under it
                let near = |q: V3,at: Pos2| screen(q).distance(at);
                let picked = |i: &usize| base.sel.get(*i)==Some(&true);
                let grip = (0..base.verts.len()).filter(picked).min_by(|&a,&b| near(base.verts[a],*from).total_cmp(&near(base.verts[b],*from)));
                let target = (0..base.verts.len()).filter(|i| !picked(i)).min_by(|&a,&b| near(base.verts[a],p).total_cmp(&near(base.verts[b],p)));
                if let (Some(g),Some(t)) = (grip,target) && near(base.verts[t],p)<16.0 {
                    by = [0,1,2].map(|a| if lock(a) { base.verts[t][a]-base.verts[g][a] } else { 0.0 });
                    paint.circle_stroke(screen(base.verts[t]),9.0,Stroke::new(2.0,egui::Color32::YELLOW));
                }
            }
            m.grab(by,radius);
        } else if *k==Key::R {
            m.rotate(v.axis.map_or(fwd,|a| [0,1,2].map(|i| if i==a { 1.0 } else { 0.0 })),d.x);
        } else {
            let f = 1.0+d.x-d.y;
            m.scale([0,1,2].map(|a| if lock(a) { f } else { 1.0 }),radius);
        }
        v.mesh = m;
    }
    let pts: Vec<Pos2> = v.mesh.verts.iter().map(|&p| screen(p)).collect();
    let depth: Vec<f32> = v.mesh.verts.iter().map(|&p| dot(p,fwd)).collect();
    let middle = |f: &Vec<usize>| f.iter().map(|&i| depth[i]).sum::<f32>()/f.len() as f32;
    let mut faces: Vec<&Vec<usize>> = v.mesh.faces.iter().collect();
    faces.sort_by(|a,b| middle(a).total_cmp(&middle(b)));
    let chosen = |i: usize| v.mesh.sel.get(i)==Some(&true);
    for f in faces {
        let fill = if f.iter().all(|&i| chosen(i)) { vis.selection.bg_fill } else { vis.widgets.inactive.bg_fill };
        // triangles without feathering: thin faces can't throw spikes
        let mut tri = egui::Mesh::default();
        for &i in f { tri.colored_vertex(pts[i],if v.xray { fill.gamma_multiply(0.3) } else { fill }); }
        for k in 1..f.len() as u32-1 { tri.add_triangle(0,k,k+1); }
        paint.add(tri);
        for k in 0..f.len() {
            let (a,b) = (f[k],f[(k+1)%f.len()]);
            let line = if chosen(a) && chosen(b) { Stroke::new(2.0,egui::Color32::ORANGE) } else { Stroke::new(1.0,vis.text_color()) };
            paint.line_segment([pts[a],pts[b]],line);
        }
    }
    // without x-ray only what can be seen is shown and picked
    let cheap = v.mesh.verts.len()*v.mesh.faces.len()<2_000_000;
    let seen: Vec<bool> = (0..pts.len()).map(|i| v.xray || !cheap || !hidden(&v.mesh,&pts,&depth,i)).collect();
    if v.mode==1 {
        for (i,p) in pts.iter().enumerate().filter(|p| seen[p.0]) {
            paint.circle_filled(*p,if chosen(i) {5.0} else {3.0},if chosen(i) {egui::Color32::ORANGE} else {vis.text_color()});
        }
    }
    let edges: Vec<(usize,usize)> = v.mesh.faces.iter().flat_map(|f| (0..f.len()).map(|k| (f[k],f[(k+1)%f.len()]))).collect();
    let edge_at = |at: Pos2| edges.iter().copied().filter(|&(a,b)| seen[a] && seen[b])
        .map(|(a,b)| (to_segment(at,pts[a],pts[b]),a,b)).min_by(|a,b| a.0.total_cmp(&b.0)).filter(|e| e.0<20.0).map(|e| (e.1,e.2));
    if v.cutting && let Some((a,b)) = res.hover_pos().and_then(edge_at) {
        let ring = v.mesh.edge_ring(a,b);
        let half = |e: (usize,usize)| pts[e.0]+(pts[e.1]-pts[e.0])*0.5;
        for f in &v.mesh.faces {
            let cut: Vec<Pos2> = (0..f.len()).map(|k| (f[k],f[(k+1)%f.len()])).filter(|&(p,q)| ring.contains(&(p.min(q),p.max(q)))).map(half).collect();
            if f.len()==4 && cut.len()==2 { paint.line_segment([cut[0],cut[1]],Stroke::new(2.0,egui::Color32::YELLOW)); }
        }
    }
    let mut picked = None;
    if res.clicked() && v.op.take().is_none() && let Some(at) = res.interact_pointer_pos() {
        picked = Some((at,ctx.input(|i| (i.modifiers.shift,i.modifiers.alt))));
    }
    if let Some((at,(shift,alt))) = picked {
        let hit_edge = edge_at(at);
        if v.cutting {
            if let Some((a,b)) = hit_edge {
                v.mark();
                v.mesh.loop_cut(a,b);
                v.cutting = false;
            }
        } else {
            let group: Vec<usize> = if alt || v.looping {
                hit_edge.map_or(Vec::new(),|(a,b)| v.mesh.edge_loop(a,b).into_iter().flat_map(|e| [e.0,e.1]).collect())
            } else {
                match v.mode {
                    2 => hit_edge.map_or(Vec::new(),|(a,b)| vec![a,b]),
                    3 => v.mesh.faces.iter().filter(|f| v.xray || f.iter().all(|&i| seen[i]))
                        .map(|f| (f.iter().fold(vec2(0.0,0.0),|s,&i| s+pts[i].to_vec2())/f.len() as f32,f))
                        .min_by(|a,b| a.0.to_pos2().distance(at).total_cmp(&b.0.to_pos2().distance(at)))
                        .map_or(Vec::new(),|f| f.1.clone()),
                    _ => (0..pts.len()).filter(|&i| seen[i] && pts[i].distance(at)<20.0)
                        .min_by(|&a,&b| pts[a].distance(at).total_cmp(&pts[b].distance(at))).into_iter().collect(),
                }
            };
            if !shift { v.mesh.sel.fill(false); }
            let on = !shift || !group.iter().all(|&i| v.mesh.sel.get(i)==Some(&true));
            for i in group {
                if let Some(s) = v.mesh.sel.get_mut(i) { *s = on; }
            }
        }
    }
    egui::Area::new(Id::new("mesh_tools")).order(egui::Order::Foreground).fixed_pos(area.min+vec2(8.0,8.0)).show(&ctx,|ui| {
        egui::Frame::popup(ui.style()).show(ui,|ui| {
            ui.set_max_width((area.width()-40.0).max(200.0));
            ui.horizontal_wrapped(|ui| toolbar(app,ui,&mut v));
        });
    });
    save(&ctx,v);
    true
}

pub fn show(app: &mut crate::app::App,ctx: &Context) {
    let mut v = load(ctx);
    if v.open && v.scene {
        crate::scene3d_ui::show(app,ctx,&v.mesh,&mut v.scene);
        save(ctx,v);
    }
}
