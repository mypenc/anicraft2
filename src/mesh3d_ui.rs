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
}

fn load(ctx: &Context) -> View {
    ctx.data_mut(|d| d.get_temp(Id::new("mesh3d"))).unwrap_or_else(|| View{open: false, hover: false, mesh: Mesh::cube(), yaw: 0.6, pitch: 0.5, soft: false, radius: 2.0, op: None, axis: None, name: "Mesh".into()})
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
        for k in [Key::G,Key::S] {
            if hit(ctx,none,k) && v.op.is_none() && let Some(p) = ctx.pointer_latest_pos() {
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
        if hit(ctx,none,Key::M) && v.op.is_none() { v.mesh.mirror(v.axis.unwrap_or(0)); }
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
            if ui.button("New cube").clicked() {
                v.mesh = Mesh::cube();
                v.op = None;
            }
            ui.checkbox(&mut v.soft,"Proportional (O)");
            ui.add(egui::Slider::new(&mut v.radius,0.1..=8.0).text("size"));
        });
        ui.label("Click/Shift select, A all, G move, S scale, X/Y/Z axis, M mirror, Ctrl +/- more/less, right-drag orbit");
        ui.horizontal_wrapped(|ui| {
            ui.text_edit_singleline(&mut v.name);
            if ui.button("Save to document").clicked() {
                app.run("library.save_mesh",serde_json::json!({"name": v.name, "mesh": v.mesh}));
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
            let near = pts.iter().enumerate().min_by(|a,b| a.1.distance(at).total_cmp(&b.1.distance(at)));
            if let Some((i,p)) = near && p.distance(at)<12.0 { v.mesh.sel[i] = !v.mesh.sel[i]; }
        }
    });
    v.open = open;
    save(ctx,v);
}
