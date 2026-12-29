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

// runs before app shortcuts so the hovered viewport wins
pub fn keys(ctx: &Context) {
    let mut v = load(ctx);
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
                if small && let Some(m) = std::fs::read_to_string(&path).ok().and_then(|t| Mesh::from_obj(&t)) {
                    v.mark();
                    v.mesh = m;
                    v.op = None;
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
