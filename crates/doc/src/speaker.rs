//! soundD: a sound placed in a 3D item. Where it is, seen from the item's camera, sets the
//! volume of each ear, frame by frame; playback and export share these voices.
use crate::sound::{Sound, frame_start};
use crate::{Document, ElementId, ElementKind, SoundId};
use anicraft_audio::{EnvPoint, Envelope, Voice, VoiceKind};
use anicraft_mesh3d::render::{EYE, camera_space, lens};
use anicraft_mesh3d::scene::{Item, Obj, Pose, pose_at};
use std::collections::BTreeMap;

/// Movie frames followed at most, over all placed 3D items with sound.
const MAX_FRAMES: usize = 40_000;

fn speaks(item: &Item) -> bool {
    item.scene.objs.iter().any(|o| o.sound.is_some())
}

/// Whether any scene places a 3D item holding a soundD.
pub(crate) fn any(doc: &Document) -> bool {
    doc.scenes.iter().flat_map(|s| &s.timeline.layers).flat_map(|l| &l.keyframes).flat_map(|k| &k.elements).any(|e| {
        matches!(e.kind, ElementKind::Symbol { symbol, .. } if doc.library_tree.items3d.get(&symbol.0).is_some_and(speaks))
    })
}

// the gains (left, right) of `obj` at the item's frame `local`, shown through an instance
fn ears(doc: &Document, item: &Item, obj: &Obj, local: u32, xf: &crate::eval::Placement) -> (f32, f32) {
    let cam = pose_at(&item.scene.cam, local).unwrap_or(Pose { rot: [25.0, 30.0, 0.0], ..Pose::default() });
    let pose = pose_at(&obj.keys, local).unwrap_or(obj.pose);
    let p = camera_space(&cam, pose.pos);
    let k = lens(p[2]);
    let at = xf.apply(anicraft_geom::Vec2::new(p[0] * k * crate::eval::UNIT_3D, -p[1] * k * crate::eval::UNIT_3D));
    let half = doc.stage.width.max(1) as f32 / 2.0;
    let pan = ((at.x - half) / half).clamp(-1.0, 1.0);
    // full volume up to the distance of the view's centre, then falling with distance
    let away = (p[0] * p[0] + p[1] * p[1] + (EYE - p[2]) * (EYE - p[2])).sqrt();
    let gain = obj.volume.unwrap_or(1.0).clamp(0.0, 1.0) * (EYE / away.max(1e-3)).min(1.0);
    (gain * (1.0 - pan).min(1.0), gain * (1.0 + pan).min(1.0))
}

/// The voices of every soundD on the scenes' layers.
pub(crate) fn voices(doc: &Document, rate: u32) -> Vec<Voice> {
    let fps = doc.stage.fps;
    let mut out = Vec::new();
    let mut budget = MAX_FRAMES;
    for (si, scene) in doc.scenes.iter().enumerate() {
        for layer in scene.timeline.layers.iter().filter(|l| !l.muted) {
            // each instance's run of frames: (movie frame, its keyframe's start, placement)
            let mut runs: BTreeMap<(ElementId, u64), Vec<(u32, u32, crate::eval::Placement, u32, crate::LoopMode)>> = BTreeMap::new();
            for (i, kf) in layer.keyframes.iter().enumerate() {
                for el in &kf.elements {
                    let ElementKind::Symbol { symbol, loop_mode, first_frame, .. } = &el.kind else { continue };
                    if !doc.library_tree.items3d.get(&symbol.0).is_some_and(speaks) {
                        continue;
                    }
                    // a tweened move pans along with it
                    let next = layer.keyframes.get(i + 1).filter(|_| kf.tween.is_some()).and_then(|n| n.elements.iter().find(|e| e.id == el.id));
                    let run = runs.entry((el.id, symbol.0)).or_default();
                    for f in 0..kf.duration {
                        if budget == 0 {
                            break;
                        }
                        budget -= 1;
                        let mut xf = el.transform;
                        if let Some(n) = next {
                            let t = f as f32 / kf.duration.max(1) as f32;
                            for m in [4, 5] {
                                xf.m[m] += (n.transform.m[m] - xf.m[m]) * t;
                            }
                        }
                        run.push((kf.start + f, f, xf, *first_frame, *loop_mode));
                    }
                }
            }
            for ((_, symbol), run) in runs {
                let Some(item) = doc.library_tree.items3d.get(&symbol) else { continue };
                let len = crate::eval::length_3d(doc, item);
                // a gap in the frames starts the sound again
                for stretch in run.chunk_by(|a, b| b.0 == a.0 + 1) {
                    let Some(&(start, ..)) = stretch.first() else { continue };
                    let begin = frame_start(u64::from(doc.scene_start(si) + start), fps, rate);
                    let span = frame_start(stretch.len() as u64, fps, rate);
                    for obj in &item.scene.objs {
                        let Some(decoded) = obj.sound.and_then(|id| doc.sound(SoundId(id))).and_then(Sound::decoded) else { continue };
                        let whole = (decoded.pcm.frames() as u64).saturating_mul(u64::from(rate)) / u64::from(decoded.pcm.rate.max(1));
                        let length = if obj.looping { span } else { span.min(whole) };
                        if length == 0 {
                            continue;
                        }
                        let points = stretch
                            .iter()
                            .enumerate()
                            .map(|(n, (frame, since, xf, first, mode))| {
                                let _ = frame;
                                let local = mode.local_frame(*since, *first, len);
                                let (left, right) = ears(doc, item, obj, local, xf);
                                EnvPoint { at: frame_start(n as u64, fps, rate), left, right }
                            })
                            .collect();
                        out.push(Voice { pcm: decoded.pcm.clone(), kind: VoiceKind::Stream, at: begin, end: begin + length, gain: 1.0, skip: 0, envelope: Envelope::new(points).map(std::sync::Arc::new), first: 0, frames: u64::MAX, lead: 0 });
                    }
                }
            }
        }
    }
    out
}
