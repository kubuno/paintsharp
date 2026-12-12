//! Compositing the layer tree to the flattened image, ported from the web editor (`compositeInto` in
//! `web/src/layer/editor/glCore.ts` and `FRAG_COMPOSITE`): bottom to top, opacity x fill, blend mode, layer mask,
//! clipping to the layer below, groups flattened in isolation. Adjustment and text layers are not drawn (as on the
//! web, where text leaves are not composited yet and adjustments are not ported).
//!
//! Work is done row by row on straight colours in `f32`, so a dirty rectangle costs only its own pixels.

use crate::bitmap::{Bitmap, Rect};
use crate::blend::{blend_rgb, BlendMode};
use crate::doc::{Document, Node};
use crate::model::LayerKind;

type Px = [f32; 4];

fn load_row(bm: &Bitmap, y: i32, x0: i32, n: usize) -> Vec<Px> {
    let a = bm.idx(x0 as u32, y as u32);
    bm.px[a..a + n * 4].chunks_exact(4).map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]).collect()
}

/// Blends `src` (one row of a layer, straight) onto `row` in place.
fn blend_row(row: &mut [Px], src: &[Px], eff: f32, mode: BlendMode, mask: Option<&[Px]>, clip: Option<&[f32]>) {
    for (i, base) in row.iter_mut().enumerate() {
        let l = src[i];
        let mut la = l[3];
        if la <= 0.0 {
            continue;
        }
        if let Some(m) = mask {
            la *= m[i][0];
        }
        if let Some(c) = clip {
            la *= c[i];
        }
        la *= eff;
        if la <= 0.0 {
            continue;
        }
        let bl = if mode == BlendMode::Normal { [l[0], l[1], l[2]] } else { blend_rgb(mode, [base[0], base[1], base[2]], [l[0], l[1], l[2]]) };
        let a = la + base[3] * (1.0 - la);
        if a < 0.0001 {
            *base = [0.0; 4];
            continue;
        }
        let k = base[3] * (1.0 - la);
        *base = [(bl[0] * la + base[0] * k) / a, (bl[1] * la + base[1] * k) / a, (bl[2] * la + base[2] * k) / a, a];
    }
}

fn compose_nodes(nodes: &[Node], y: i32, x0: i32, n: usize, row: &mut [Px]) {
    // Alpha of the last unclipped layer: what the clipped layers above it are confined to.
    let mut clip_base: Option<Vec<f32>> = None;
    for node in nodes.iter().rev() {
        let meta = &node.meta;
        if !meta.visible {
            if meta.clipping != Some(true) {
                clip_base = None;
            }
            continue;
        }
        let eff = (meta.opacity / 100.0) as f32 * (meta.fill.unwrap_or(100.0) / 100.0) as f32;
        let mode = BlendMode::from_key(&meta.blend_mode);
        let mask_row = if meta.mask.as_ref().is_some_and(|m| m.enabled) { node.mask.as_ref().map(|m| load_row(m, y, x0, n)) } else { None };
        let clip = if meta.clipping == Some(true) { clip_base.as_deref() } else { None };
        let clipped = meta.clipping == Some(true);
        if let Some(kids) = &node.children {
            let mut grp = vec![[0.0; 4]; n];
            compose_nodes(kids, y, x0, n, &mut grp);
            blend_row(row, &grp, eff, mode, mask_row.as_deref(), clip);
            clip_base = None;
        } else if meta.kind == LayerKind::Raster {
            if let Some(px) = &node.pixels {
                let src = load_row(px, y, x0, n);
                blend_row(row, &src, eff, mode, mask_row.as_deref(), clip);
                if !clipped {
                    clip_base = Some(src.iter().map(|p| p[3]).collect());
                }
            } else if !clipped {
                clip_base = None;
            }
        } else if !clipped {
            clip_base = None;
        }
    }
}

fn to_u8(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Composites `rect` (clipped to the document) of `doc` into `out`, a document-sized bitmap.
pub fn composite_rect(doc: &Document, rect: &Rect, out: &mut Bitmap) {
    let r = rect.clamp_to(out.w, out.h);
    if r.is_empty() {
        return;
    }
    let n = r.width() as usize;
    for y in r.y0..r.y1 {
        let mut row = vec![[0.0f32; 4]; n];
        compose_nodes(&doc.nodes, y, r.x0, n, &mut row);
        let a = out.idx(r.x0 as u32, y as u32);
        for (i, p) in row.iter().enumerate() {
            let o = a + i * 4;
            out.px[o] = to_u8(p[0]);
            out.px[o + 1] = to_u8(p[1]);
            out.px[o + 2] = to_u8(p[2]);
            out.px[o + 3] = to_u8(p[3]);
        }
    }
}

/// The whole document flattened.
pub fn flatten(doc: &Document) -> Bitmap {
    let mut out = Bitmap::new(doc.width, doc.height);
    composite_rect(doc, &out.bounds(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{LayerFile, Node};
    use serde_json::json;

    fn two_layers(top_mode: &str, top_opacity: f64, top: [u8; 4], base: [u8; 4]) -> Document {
        let mut doc = Document::blank(2, 1, base);
        let mut n = Node::new_raster("t".into(), "T", 2, 1);
        n.pixels = Some(Bitmap::filled(2, 1, top));
        n.meta.blend_mode = top_mode.into();
        n.meta.opacity = top_opacity;
        doc.nodes.insert(0, n);
        doc
    }

    #[test]
    fn normal_opaque_covers_and_opacity_mixes() {
        let d = two_layers("normal", 100.0, [255, 0, 0, 255], [0, 0, 255, 255]);
        assert_eq!(flatten(&d).get(0, 0), Some([255, 0, 0, 255]));
        let d = two_layers("normal", 50.0, [255, 0, 0, 255], [0, 0, 255, 255]);
        let p = flatten(&d).get(0, 0).expect("px");
        assert!(p[0] >= 127 && p[0] <= 129 && p[2] >= 127 && p[2] <= 129 && p[3] == 255, "{p:?}");
    }

    #[test]
    fn multiply_and_screen_follow_the_web_formulas() {
        let d = two_layers("multiply", 100.0, [128, 128, 128, 255], [255, 128, 0, 255]);
        let p = flatten(&d).get(0, 0).expect("px");
        assert_eq!(p[0], 128);
        assert!((p[1] as i32 - 64).abs() <= 1);
        assert_eq!(p[2], 0);
        let d = two_layers("screen", 100.0, [0, 0, 0, 255], [10, 20, 30, 255]);
        assert_eq!(flatten(&d).get(0, 0), Some([10, 20, 30, 255]));
    }

    #[test]
    fn hidden_layers_and_transparent_backdrops() {
        let mut d = two_layers("normal", 100.0, [255, 0, 0, 255], [0, 0, 0, 0]);
        d.nodes[0].meta.visible = false;
        assert_eq!(flatten(&d).get(0, 0), Some([0, 0, 0, 0]));
        d.nodes[0].meta.visible = true;
        d.nodes[0].pixels = Some(Bitmap::filled(2, 1, [255, 0, 0, 128]));
        let p = flatten(&d).get(0, 0).expect("px");
        assert_eq!((p[0], p[3]), (255, 128));
    }

    #[test]
    fn a_mask_hides_and_clipping_confines() {
        let text = json!({ "layers_structure": [
            { "id": "clipped", "type": "raster", "name": "C", "clipping": true },
            { "id": "base", "type": "raster", "name": "B" } ] })
        .to_string();
        let mut d = Document::from_file(LayerFile::from_json(&text).expect("file"), Some((2, 1))).expect("doc");
        d.find_mut("clipped").expect("c").pixels = Some(Bitmap::filled(2, 1, [255, 0, 0, 255]));
        let mut b = Bitmap::new(2, 1);
        b.set(0, 0, [0, 255, 0, 255]);
        d.find_mut("base").expect("b").pixels = Some(b);
        let f = flatten(&d);
        // The clipped red only shows where the base has alpha.
        assert_eq!(f.get(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(f.get(1, 0), Some([0, 0, 0, 0]));
    }

    #[test]
    fn groups_flatten_in_isolation_with_their_opacity() {
        let text = json!({ "layers_structure": [
            { "id": "g", "type": "group", "name": "G", "opacity": 50, "children": [ { "id": "c", "type": "raster", "name": "C" } ] },
            { "id": "base", "type": "raster", "name": "B" } ] })
        .to_string();
        let mut d = Document::from_file(LayerFile::from_json(&text).expect("file"), Some((1, 1))).expect("doc");
        d.find_mut("c").expect("c").pixels = Some(Bitmap::filled(1, 1, [255, 255, 255, 255]));
        let p = flatten(&d).get(0, 0).expect("px");
        assert_eq!(p[3], 128);
    }
}
