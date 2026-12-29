use anicraft_mesh3d::{Mesh,scene::{Pose,Scene,pose_at}};
use egui::{Context,DragValue,Id,Sense,Shape,Stroke,vec2};

pub fn show(app: &mut crate::app::App,ctx: &Context,mesh: &Mesh,open: &mut bool) {
    let mut sc: Scene = app.s.doc.library_tree.scene.clone();
    let old = sc.clone();
    let frame = app.s.frame;
    let sel_id = Id::new("scene3d_sel");
    let mut sel: usize = ctx.data_mut(|d| d.get_temp(sel_id)).unwrap_or(0);
    let mut drag = false;
    egui::Window::new("3D scene").open(open).default_size([480.0,420.0]).show(ctx,|ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add edited mesh").clicked() {
                sel = sc.objs.len();
                sc.objs.push(anicraft_mesh3d::scene::Obj{name: format!("meshD {}",sel+1), mesh: mesh.clone(), ..Default::default()});
            }
            for (i,o) in sc.objs.iter().enumerate() {
                ui.selectable_value(&mut sel,i,&o.name);
            }
        });
        let cam_id = Id::new("scene3d_cam");
        let mut free: Pose = ui.data_mut(|d| d.get_temp(cam_id)).unwrap_or(Pose{rot: [25.0,30.0,0.0], ..Default::default()});
        if let Some(o) = sc.objs.get_mut(sel) {
            let mut p = pose_at(&o.keys,frame).unwrap_or(o.pose);
            let was = p;
            ui.horizontal_wrapped(|ui| {
                for (label,vals,speed) in [("Move",&mut p.pos,0.05),("Rotate",&mut p.rot,1.0)] {
                    ui.label(label);
                    for v in vals {
                        let r = ui.add(DragValue::new(v).speed(speed));
                        drag |= r.dragged();
                    }
                }
                ui.label("Scale");
                drag |= ui.add(DragValue::new(&mut p.scale).speed(0.02)).dragged();
            });
            if p!=was {
                if o.keys.is_empty() { o.pose = p; } else { o.keys.insert(frame,p); }
            }
            let mut rgb = o.color.unwrap_or(anicraft_mesh3d::scene::TOON);
            ui.horizontal(|ui| {
                ui.label("Colour");
                if ui.color_edit_button_srgb(&mut rgb).changed() { o.color = Some(rgb); }
                drag |= ui.input(|i| i.pointer.primary_down()) && egui::Popup::is_any_open(ui.ctx());
            });
            ui.horizontal(|ui| {
                if ui.button(format!("Key object at frame {}",frame+1)).clicked() { o.keys.insert(frame,p); }
                if ui.button("Delete key").clicked() { o.keys.remove(&frame); }
            });
        }
        ui.horizontal(|ui| {
            if ui.button("Key camera").clicked() { sc.cam.insert(frame,free); }
            if ui.button("Clear camera keys").clicked() { sc.cam.clear(); }
        });
        let (res,paint) = ui.allocate_painter(ui.available_size().max(vec2(320.0,240.0)),Sense::drag());
        let keyed = pose_at(&sc.cam,frame);
        if res.dragged() {
            free = keyed.unwrap_or(free);
            free.rot[1] += res.drag_delta().x*0.5;
            free.rot[0] += res.drag_delta().y*0.5;
        }
        ui.data_mut(|d| d.insert_temp(cam_id,free));
        let cam = if res.dragged() { free } else { keyed.unwrap_or(free) };
        let (sp,cp) = cam.rot[0].to_radians().sin_cos();
        let (sy,cy) = cam.rot[1].to_radians().sin_cos();
        let zoom = res.rect.height()/8.0;
        let vis = ui.visuals();
        let mut faces = Vec::new();
        for (i,o) in sc.objs.iter().enumerate() {
            let pose = pose_at(&o.keys,frame).unwrap_or(o.pose);
            let pts: Vec<_> = o.mesh.verts.iter().map(|&v| {
                let [x,y,z] = pose.apply(v);
                let depth = z*cy-x*sy;
                (res.rect.center()+vec2(x*cy+z*sy,-(y*cp-depth*sp))*zoom,y*sp+depth*cp)
            }).collect();
            for f in &o.mesh.faces {
                let d = f.iter().map(|&k| pts[k].1).sum::<f32>()/f.len() as f32;
                faces.push((d,i,o.color.unwrap_or(anicraft_mesh3d::scene::TOON),f.iter().map(|&k| pts[k].0).collect::<Vec<_>>()));
            }
        }
        faces.sort_by(|a,b| a.0.total_cmp(&b.0));
        for (_,i,[r,g,b],pts) in faces {
            let line = if i==sel { vis.selection.bg_fill } else { vis.text_color() };
            paint.add(Shape::convex_polygon(pts,egui::Color32::from_rgb(r,g,b),Stroke::new(1.0,line)));
        }
    });
    ctx.data_mut(|d| d.insert_temp(sel_id,sel));
    // one undo step per edit: hold back while a value is being dragged
    let pend_id = Id::new("scene3d_pend");
    if drag {
        ctx.data_mut(|d| d.insert_temp(pend_id,sc));
    } else {
        let pend: Option<Scene> = ctx.data_mut(|d| d.remove_temp(pend_id));
        let next = if sc!=old { Some(sc) } else { pend };
        if let Some(next) = next.filter(|n| *n!=old) { app.run("library.set_scene",serde_json::json!({"scene": next})); }
    }
}
