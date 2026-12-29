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
}

impl View {
    fn mark(&mut self) {
        if self.hist.len()>=50 { self.hist.remove(0); }
        self.hist.push(self.mesh.clone());
    }
}

fn load(ctx: &Context) -> View {
    ctx.data_mut(|d| d.get_temp(Id::new("mesh3d"))).unwrap_or_else(|| View{open: false, hover: false, mesh: Mesh::cube(), yaw: 0.6, pitch: 0.5, soft: false, radius: 2.0, op: None, axis: None, name: "Mesh".into(), scene: false, mode: 1, hist: Vec::new(), bevel: 0.2})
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
    if which=="meshstage" {
        let a = save(app,"Bevel box",cube,[242,158,77]);
        let b = save(app,"Ball",Mesh::sphere(),[90,190,230]);
        let c = save(app,"Cone",Mesh::cone(),[150,210,110]);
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

/// The meshD / threeD material rows in Properties.
pub fn material_rows(app: &mut crate::app::App,ui: &mut egui::Ui,symbol: u64) {
    use anicraft_mesh3d::scene::{TOON,Tex};
    let Some(item) = app.s.doc.library_tree.items3d.get(&symbol) else { return };
    let objs: Vec<_> = item.scene.objs.iter().map(|o| (o.name.clone(),o.tex,o.color.unwrap_or(TOON),o.glow.unwrap_or(1.0),o.ink.unwrap_or(1.5))).collect();
    let mut choices: Vec<(Option<Tex>,String)> = vec![(None,"Colour only".into())];
    choices.extend(app.s.doc.bitmaps.iter().map(|b| (Some(Tex::Bitmap(b.id.0)),format!("Bitmap: {}",b.name))));
    choices.extend(app.s.doc.library.iter().filter(|s| !app.s.doc.library_tree.items3d.contains_key(&s.id.0)).map(|s| (Some(Tex::Graphic(s.id.0)),format!("Graphic: {}",s.name))));
    ui.label(if item.flat { "meshD: toon emission material" } else { "threeD: toon emission materials" });
    let mut change = None;
    for (i,(name,tex,mut color,mut glow,mut ink)) in objs.into_iter().enumerate() {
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

pub fn show(app: &mut crate::app::App,ctx: &Context) {
    let mut v = load(ctx);
    if !v.open { return; }
    let mut open = true;
    egui::Window::new("3D mesh").open(&mut open).default_size([480.0,420.0]).show(ctx,|ui| {
        ui.horizontal(|ui| {
            for (label,make) in [("Cube",Mesh::cube as fn() -> Mesh),("Sphere",Mesh::sphere),("Cone",Mesh::cone),("Cylinder",Mesh::cylinder)] {
                if ui.button(label).clicked() {
                    v.mark();
                    v.mesh = make();
                    v.op = None;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if ui.button("Import OBJ").clicked() && let Some(path) = rfd::FileDialog::new().add_filter("OBJ",&["obj"]).pick_file() {
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len()<8_000_000);
                if small && let Ok(text) = std::fs::read_to_string(&path) && let Some(m) = Mesh::from_obj(&text) {
                    v.mark();
                    v.mesh = m;
                    v.op = None;
                    v.name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("Mesh").to_string();
                    let texture = obj_texture(&path,&text).map(|d| anicraft_engine::doc::base64_encode(&d));
                    app.run("library.import_obj",serde_json::json!({"name": v.name, "obj": text, "texture": texture}));
                }
            }
            ui.checkbox(&mut v.scene,"Scene");
            ui.checkbox(&mut v.soft,"Proportional (O)");
            ui.add(egui::Slider::new(&mut v.radius,0.1..=8.0).text("size"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::Slider::new(&mut v.bevel,0.01..=1.0).text("bevel"));
            if ui.button("Bevel edges (Ctrl+B)").clicked() {
                v.mark();
                v.mesh.bevel_edges(v.bevel);
            }
            if ui.button("Bevel verts (Ctrl+Shift+B)").clicked() {
                v.mark();
                v.mesh.bevel_verts(v.bevel);
            }
        });
        ui.label("1/2/3 vert/edge/face, A all, G move, R rotate, S scale, E extrude, B bevel face, Del, Ctrl+Z, X/Y/Z axis, M mirror, Ctrl +/- more/less, right-drag orbit");
        ui.horizontal_wrapped(|ui| {
            ui.text_edit_singleline(&mut v.name);
            if ui.button("Save to document").clicked() {
                app.run("library.save_mesh",serde_json::json!({"name": v.name, "mesh": v.mesh}));
            }
            if ui.button("Save as meshD").clicked() {
                let obj = anicraft_mesh3d::scene::Obj{name: v.name.clone(), mesh: v.mesh.clone(), ..Default::default()};
                let scene = anicraft_mesh3d::scene::Scene{objs: vec![obj], ..Default::default()};
                app.run("library.save_3d",serde_json::json!({"name": v.name, "flat": true, "scene": scene}));
            }
            if ui.button("Save scene as threeD").clicked() {
                app.run("library.save_3d",serde_json::json!({"name": v.name, "flat": false, "scene": app.s.doc.library_tree.scene}));
            }
            for (name,m) in &app.s.doc.library_tree.meshes {
                if ui.button(name).clicked() && let Some(m) = m.clone().checked() {
                    v.mesh = m;
                    v.name = name.clone();
                    v.op = None;
                }
            }
        });
        let size = ui.available_size().max(vec2(320.0,260.0));
        let (res,paint) = ui.allocate_painter(size,Sense::click_and_drag());
        v.hover = res.hovered();
        if res.dragged_by(egui::PointerButton::Secondary) && v.op.is_none() {
            v.yaw += res.drag_delta().x*0.01;
            v.pitch = (v.pitch+res.drag_delta().y*0.01).clamp(-1.5,1.5);
        }
        let (sy,cy) = v.yaw.sin_cos();
        let (sp,cp) = v.pitch.sin_cos();
        let right = [cy,0.0,sy];
        let up = [sy*sp,cp,-cy*sp];
        let fwd = [-sy*cp,sp,cy*cp];
        let dot = |a: V3,b: V3| a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
        let zoom = res.rect.height()/6.0;
        let mid = res.rect.center();
        if let Some((k,base,from)) = &v.op && let Some(p) = ctx.pointer_latest_pos() {
            let mut m = base.clone();
            let d = (p-*from)/zoom;
            let lock = |a: usize| v.axis.is_none_or(|x| x==a);
            let radius = if v.soft { v.radius } else { 0.0 };
            if *k==Key::G {
                m.grab([0,1,2].map(|a| if lock(a) { right[a]*d.x-up[a]*d.y } else { 0.0 }),radius);
            } else if *k==Key::R {
                m.rotate(v.axis.map_or(fwd,|a| [0,1,2].map(|i| if i==a { 1.0 } else { 0.0 })),d.x);
            } else {
                let f = 1.0+d.x-d.y;
                m.scale([0,1,2].map(|a| if lock(a) { f } else { 1.0 }),radius);
            }
            v.mesh = m;
        }
        let pts: Vec<Pos2> = v.mesh.verts.iter().map(|&p| mid+vec2(dot(p,right),-dot(p,up))*zoom).collect();
        let depth = |f: &Vec<usize>| f.iter().map(|&i| dot(v.mesh.verts[i],fwd)).sum::<f32>()/f.len() as f32;
        let mut faces: Vec<&Vec<usize>> = v.mesh.faces.iter().collect();
        faces.sort_by(|a,b| depth(a).total_cmp(&depth(b)));
        let vis = ui.visuals();
        let line = Stroke::new(1.0,vis.text_color());
        for f in faces {
            paint.add(Shape::convex_polygon(f.iter().map(|&i| pts[i]).collect(),vis.widgets.inactive.bg_fill,line));
        }
        for (p,&s) in pts.iter().zip(&v.mesh.sel) {
            paint.circle_filled(*p,if s {5.0} else {3.0},if s {vis.selection.bg_fill} else {vis.text_color()});
        }
        if res.clicked() && v.op.take().is_none() && let Some(at) = res.interact_pointer_pos() {
            if !ui.input(|i| i.modifiers.shift) { v.mesh.sel.fill(false); }
            let groups: Vec<Vec<usize>> = match v.mode {
                2 => v.mesh.faces.iter().flat_map(|f| (0..f.len()).map(|k| vec![f[k],f[(k+1)%f.len()]])).collect(),
                3 => v.mesh.faces.clone(),
                _ => (0..pts.len()).map(|i| vec![i]).collect(),
            };
            let dist = |g: &Vec<usize>| (g.iter().fold(vec2(0.0,0.0),|s,&i| s+pts[i].to_vec2())/g.len() as f32).to_pos2().distance(at);
            if let Some(g) = groups.iter().min_by(|a,b| dist(a).total_cmp(&dist(b))) && dist(g)<20.0 {
                let on = !g.iter().all(|&i| v.mesh.sel[i]);
                g.iter().for_each(|&i| v.mesh.sel[i] = on);
            }
        }
    });
    v.open = open;
    if v.scene { crate::scene3d_ui::show(app,ctx,&v.mesh,&mut v.scene); }
    save(ctx,v);
}
