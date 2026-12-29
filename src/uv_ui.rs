//! UV editor over the stage while a graphic is open, with a live 3D preview.
use anicraft_engine::doc::{Document,Scene,SymbolId,SymbolKind,Timeline};
use anicraft_mesh3d::scene::{Item,Pose,Tex};
use egui::{Color32,Context,Id,Order,Pos2,Rect,Sense,Stroke,TextureHandle,pos2,vec2};
use std::sync::Arc;

const SIZE: f32 = 256.0;

#[derive(Clone)]
struct Uv {
    on: bool,
    target: Option<(u64,usize)>,
    // corners as edited; None until a drag starts
    pending: Option<Vec<Vec<[f32;2]>>>,
    yaw: f32,
    pitch: f32,
    picture: Option<(Timeline,TextureHandle)>,
}

// the graphic alone, as the texture square
fn picture(ctx: &Context,doc: &Document,timeline: &Timeline) -> Option<TextureHandle> {
    let mut d = doc.clone();
    d.stage.width = SIZE as u32;
    d.stage.height = SIZE as u32;
    let mut scene = Scene::new("uv");
    scene.timeline = timeline.clone();
    d.scenes = vec![Arc::new(scene)];
    Arc::make_mut(&mut d.library_tree).scene = Default::default();
    let png = anicraft_engine::render_png(&d,0,1.0).ok()?;
    let px = anicraft_engine::doc::decode_png(&png)?;
    let image = egui::ColorImage::from_rgba_unmultiplied([px.width as usize,px.height as usize],&px.rgba);
    Some(ctx.load_texture("uv_picture",image,egui::TextureOptions::LINEAR))
}

// every face in its own cell of a grid
fn unwrap(uvs: &mut [Vec<[f32;2]>]) {
    let side = (uvs.len() as f32).sqrt().ceil().max(1.0);
    for (i,face) in uvs.iter_mut().enumerate() {
        let cell = [(i as f32 % side),(i as f32/side).floor()];
        let n = face.len() as f32;
        for (k,uv) in face.iter_mut().enumerate() {
            let (s,c) = ((k as f32+0.5)/n*std::f32::consts::TAU).sin_cos();
            *uv = [(cell[0]+0.5+c*0.65)/side,(cell[1]+0.5+s*0.65)/side];
        }
    }
}

pub fn overlay(app: &mut crate::app::App,ctx: &Context,origin: Pos2,zoom: f32,canvas: Rect) {
    let Some(graphic) = app.s.editing_symbol() else { return };
    let Some(sym) = app.s.doc.symbol(graphic).filter(|s| s.kind==SymbolKind::Graphic) else { return };
    let timeline = sym.timeline.clone();
    let key = Id::new(("uv_editor",graphic.0));
    let mut st: Uv = ctx.data_mut(|d| d.get_temp(key)).unwrap_or(Uv{on: false, target: None, pending: None, yaw: 30.0, pitch: 25.0, picture: None});
    let targets: Vec<(u64,usize,String,bool)> = app.s.doc.library_tree.items3d.iter()
        .flat_map(|(&id,item)| item.scene.objs.iter().enumerate().map(move |(i,o)| (id,i,o.tex==Some(Tex::Graphic(graphic.0)),o.name.clone())))
        .map(|(id,i,used,name)| {
            let item = app.s.doc.symbol(SymbolId(id)).map_or("?",|s| s.name.as_str());
            (id,i,format!("{item} / {name}"),used)
        }).collect();
    if targets.is_empty() { return; }
    if !st.target.is_some_and(|t| targets.iter().any(|x| (x.0,x.1)==t)) {
        st.target = targets.iter().find(|x| x.3).or(targets.first()).map(|x| (x.0,x.1));
        st.pending = None;
    }
    if crate::mesh3d_ui::DEMO.load(std::sync::atomic::Ordering::Relaxed)==2 { st.on = true; }
    let mut apply = false;
    egui::Area::new(Id::new("uv_bar")).order(Order::Foreground).fixed_pos(canvas.min+vec2(8.0,8.0)).show(ctx,|ui| {
        egui::Frame::popup(ui.style()).show(ui,|ui| {
            ui.horizontal(|ui| {
                ui.toggle_value(&mut st.on,"UV editor");
                if !st.on { return; }
                let current = targets.iter().find(|x| Some((x.0,x.1))==st.target).map_or("",|x| x.2.as_str());
                egui::ComboBox::from_id_salt("uv_target").selected_text(current).show_ui(ui,|ui| {
                    for x in &targets {
                        if ui.selectable_value(&mut st.target,Some((x.0,x.1)),&x.2).changed() { st.pending = None; }
                    }
                });
                apply = ui.button("Use as texture").clicked();
            });
        });
    });
    let Some((symbol,object)) = st.target else { return };
    if apply {
        app.run("library.set_material",serde_json::json!({"symbol": symbol, "object": object, "tex": Tex::Graphic(graphic.0)}));
    }
    let Some(obj) = app.s.doc.library_tree.items3d.get(&symbol).and_then(|i| i.scene.objs.get(object)).cloned() else { return };
    if !st.on {
        ctx.data_mut(|d| d.insert_temp(key,st));
        return;
    }
    let stored: Vec<_> = (0..obj.mesh.faces.len()).map(|i| obj.mesh.face_uv(i)).collect();
    let mut uvs = st.pending.clone().filter(|p| p.len()==stored.len()).unwrap_or_else(|| stored.clone());
    let screen = |uv: [f32;2]| pos2(origin.x+uv[0]*SIZE*zoom,origin.y+uv[1]*SIZE*zoom);
    let paint = ctx.layer_painter(egui::LayerId::new(Order::Middle,Id::new("uv_wires"))).with_clip_rect(canvas);
    let line = Stroke::new(1.0,Color32::from_rgb(0,170,255));
    paint.rect_stroke(Rect::from_min_max(screen([0.0,0.0]),screen([1.0,1.0])),0.0,Stroke::new(1.0,Color32::GRAY),egui::StrokeKind::Outside);
    for face in &uvs {
        for k in 0..face.len() {
            paint.line_segment([screen(face[k]),screen(face[(k+1)%face.len()])],line);
        }
    }
    // corners at the same spot move together
    let mut points: Vec<[f32;2]> = Vec::new();
    for &p in uvs.iter().flatten() {
        if points.len()<600 && !points.contains(&p) { points.push(p); }
    }
    let mut released = false;
    for (n,&p) in points.iter().enumerate() {
        let at = screen(p);
        if !canvas.contains(at) { continue; }
        egui::Area::new(Id::new(("uv_point",n))).order(Order::Foreground).fixed_pos(at-vec2(5.0,5.0)).show(ctx,|ui| {
            let (rect,res) = ui.allocate_exact_size(vec2(10.0,10.0),Sense::drag());
            ui.painter().circle_filled(rect.center(),if res.hovered() { 5.0 } else { 3.5 },line.color);
            if res.dragged() {
                let d = res.drag_delta()/(SIZE*zoom);
                let to = [p[0]+d.x,p[1]+d.y];
                uvs.iter_mut().flatten().filter(|c| **c==p).for_each(|c| *c = to);
                st.pending = Some(uvs.clone());
            }
            released |= res.drag_stopped();
        });
    }
    if st.picture.as_ref().is_none_or(|p| p.0!=timeline) {
        st.picture = picture(ctx,&app.s.doc,&timeline).map(|h| (timeline,h));
    }
    let mut commit = released;
    egui::Window::new("3D preview").default_size([260.0,280.0]).default_pos(canvas.right_top()+vec2(-290.0,40.0)).show(ctx,|ui| {
        if ui.button("Unwrap faces").clicked() {
            unwrap(&mut uvs);
            st.pending = Some(uvs.clone());
            commit = true;
        }
        let (rect,res) = ui.allocate_exact_size(ui.available_size().max(vec2(240.0,240.0)),Sense::drag());
        st.yaw += res.drag_delta().x*0.5;
        st.pitch = (st.pitch+res.drag_delta().y*0.5).clamp(-89.0,89.0);
        let mut live = obj.clone();
        live.mesh.uvs = uvs.clone();
        live.tex = Some(Tex::Graphic(graphic.0));
        let mut item = Item{flat: true, ..Default::default()};
        item.scene.objs.push(live);
        item.scene.cam.insert(0,Pose{rot: [st.pitch,st.yaw,0.0], ..Default::default()});
        let unit = rect.width().min(rect.height())/4.0;
        let paint = ui.painter_at(rect);
        for face in item.scene.project(0) {
            let pts: Vec<Pos2> = face.pts.iter().map(|p| rect.center()+vec2(p.0,p.1)*unit).collect();
            let [r,g,b] = face.rgb;
            paint.add(egui::Shape::convex_polygon(pts.clone(),Color32::from_rgb(r,g,b),Stroke::new(1.0,Color32::BLACK)));
            let Some(picture) = &st.picture else { continue };
            let mut mesh = egui::Mesh::with_texture(picture.1.id());
            for tri in &face.tris {
                for (p,uv) in tri.pts.iter().zip(&tri.uv) {
                    mesh.indices.push(mesh.vertices.len() as u32);
                    mesh.vertices.push(egui::epaint::Vertex{pos: rect.center()+vec2(p.0,p.1)*unit, uv: pos2(uv[0],uv[1]), color: Color32::WHITE});
                }
            }
            paint.add(mesh);
        }
    });
    if commit && st.pending.take().is_some() {
        app.run("library.set_uvs",serde_json::json!({"symbol": symbol, "object": object, "uvs": uvs}));
    }
    ctx.data_mut(|d| d.insert_temp(key,st));
}
