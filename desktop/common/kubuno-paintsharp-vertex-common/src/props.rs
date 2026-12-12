//! The properties of the active object as the Properties panel shows and edits them: strings for the fields, and the
//! edits (a key and the text typed) turned into [`Editor`] operations. Portable and tested here; the window only
//! binds the values and forwards the edits.

use kubuno_paintsharp_vertex_core::math::{hex_color, parse_hex_color};
use kubuno_paintsharp_vertex_core::scene::SceneObject;
use kubuno_paintsharp_vertex_core::{Editor, Vec3};

/// What the panel shows of an object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjectProps {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Position, rotation (DEGREES) and scale, as the field texts.
    pub position: [String; 3],
    pub rotation: [String; 3],
    pub scale: [String; 3],
    /// `#rrggbb`.
    pub color: String,
    /// 0..=100.
    pub roughness: f32,
    pub metalness: f32,
    pub opacity: f32,
    pub flat: bool,
    pub visible: bool,
    pub locked: bool,
    /// A container has no material.
    pub has_material: bool,
}

/// A number as a field text: up to 4 decimals, no trailing zeros.
pub fn format_number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// A typed number (a comma is accepted as the decimal mark), `None` while it is not a finite number.
pub fn parse_number(text: &str) -> Option<f64> {
    let v: f64 = text.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

fn triple(v: Vec3, f: impl Fn(f64) -> f64) -> [String; 3] {
    [format_number(f(v.x)), format_number(f(v.y)), format_number(f(v.z))]
}

impl ObjectProps {
    pub fn of(o: &SceneObject) -> ObjectProps {
        let deg = |r: f64| r.to_degrees();
        ObjectProps {
            id: o.id.clone(),
            name: o.name.clone(),
            kind: o.prim_type.clone(),
            position: triple(o.position_v(), |v| v),
            rotation: triple(o.rotation_v(), deg),
            scale: triple(o.scale_v(), |v| v),
            color: o.color.clone().unwrap_or_else(|| kubuno_paintsharp_vertex_core::scene::DEFAULT_OBJECT_COLOR.to_string()),
            roughness: (o.roughness_or_default() * 100.0) as f32,
            metalness: (o.metalness_or_default() * 100.0) as f32,
            opacity: (o.opacity_or_one() * 100.0) as f32,
            flat: o.shade_flat.unwrap_or(false),
            visible: o.visible,
            locked: o.is_locked(),
            has_material: o.prim_type != "container",
        }
    }
}

fn axis_of(key: &str) -> Option<usize> {
    match key.rsplit('.').next()? {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

/// Applies the edit `key` = `text` to object `id`; returns whether anything was understood and applied. Text that
/// is not (yet) a valid value - half-typed - changes nothing.
pub fn apply_edit(editor: &mut Editor, id: &str, key: &str, text: &str) -> bool {
    let Some(o) = editor.object(id) else { return false };
    match key {
        "name" => {
            let name = text.trim();
            if name.is_empty() {
                return false;
            }
            editor.rename(id, name);
        }
        "color" => {
            let Some(c) = parse_hex_color(text) else { return false };
            editor.set_color(id, &hex_color(c));
        }
        "roughness" | "metalness" | "opacity" => {
            let Some(v) = parse_number(text) else { return false };
            let v = (v / 100.0).clamp(0.0, 1.0);
            match key {
                "roughness" => editor.set_roughness(id, v),
                "metalness" => editor.set_metalness(id, v),
                _ => editor.set_opacity(id, v),
            }
        }
        "flat" => editor.set_shade_flat(id, text == "true"),
        "visible" => editor.set_visible(id, text == "true"),
        "locked" => editor.set_locked(id, text == "true"),
        k if k.starts_with("pos.") || k.starts_with("rot.") || k.starts_with("scl.") => {
            let (Some(axis), Some(v)) = (axis_of(k), parse_number(text)) else { return false };
            let mut vec = match &k[..3] {
                "pos" => o.position_v(),
                "rot" => o.rotation_v(),
                _ => o.scale_v(),
            }
            .to_array();
            match &k[..3] {
                "rot" => vec[axis] = v.to_radians(),
                "scl" => vec[axis] = v,
                _ => vec[axis] = v,
            }
            let v3 = Vec3::from_array(vec);
            match &k[..3] {
                "pos" => editor.set_position(id, v3),
                "rot" => editor.set_rotation(id, v3),
                _ => editor.set_scale(id, v3),
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_vertex_core::{Prim, Scene};

    fn editor() -> (Editor, String) {
        let mut e = Editor::new(Scene::default(), 1);
        let id = e.add_primitive(Prim::Box, "Cube");
        (e, id)
    }

    #[test]
    fn numbers_format_compactly_and_parse_with_a_comma() {
        assert_eq!(format_number(1.0), "1");
        assert_eq!(format_number(0.123456), "0.1235");
        assert_eq!(format_number(-0.00001), "0");
        assert_eq!(parse_number(" 1,5 "), Some(1.5));
        assert_eq!(parse_number("1."), Some(1.0));
        assert_eq!(parse_number("-"), None);
        assert_eq!(parse_number("abc"), None);
    }

    #[test]
    fn the_panel_shows_degrees_and_percents() {
        let (mut e, id) = editor();
        e.set_rotation(&id, Vec3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0));
        e.set_opacity(&id, 0.5);
        let p = ObjectProps::of(e.object(&id).expect("o"));
        assert_eq!(p.rotation, ["0", "90", "0"]);
        assert_eq!(p.opacity, 50.0);
        assert_eq!(p.scale, ["1", "1", "1"]);
        assert!(p.has_material);
    }

    #[test]
    fn typing_a_position_moves_one_axis() {
        let (mut e, id) = editor();
        assert!(apply_edit(&mut e, &id, "pos.x", "2,5"));
        let o = e.object(&id).expect("o");
        assert_eq!(o.position[0], 2.5);
        assert_eq!(o.position[2], 0.0);
    }

    #[test]
    fn typing_a_rotation_in_degrees_stores_radians() {
        let (mut e, id) = editor();
        assert!(apply_edit(&mut e, &id, "rot.z", "180"));
        let r = e.object(&id).expect("o").rotation.expect("rot");
        assert!((r[2] - std::f64::consts::PI).abs() < 1e-12);
    }

    #[test]
    fn half_typed_text_changes_nothing_and_records_nothing() {
        let (mut e, id) = editor();
        e.mark_saved();
        assert!(!apply_edit(&mut e, &id, "pos.y", "-"));
        assert!(!apply_edit(&mut e, &id, "color", "#12"));
        assert!(!apply_edit(&mut e, &id, "name", "  "));
        assert!(!e.is_dirty());
    }

    #[test]
    fn the_material_edits_apply() {
        let (mut e, id) = editor();
        assert!(apply_edit(&mut e, &id, "color", "#FF8800"));
        assert!(apply_edit(&mut e, &id, "roughness", "30"));
        assert!(apply_edit(&mut e, &id, "metalness", "250"));
        assert!(apply_edit(&mut e, &id, "flat", "true"));
        let o = e.object(&id).expect("o");
        assert_eq!(o.color.as_deref(), Some("#ff8800"));
        assert_eq!((o.roughness, o.metalness, o.shade_flat), (Some(0.3), Some(1.0), Some(true)));
    }

    #[test]
    fn typing_digit_by_digit_is_one_undo_step() {
        let (mut e, id) = editor();
        for t in ["1", "12", "12.", "12.5"] {
            apply_edit(&mut e, &id, "pos.x", t);
        }
        assert_eq!(e.object(&id).expect("o").position[0], 12.5);
        e.undo();
        assert!((e.object(&id).expect("o").position[0] - 0.0).abs() < 1e-9, "the add is one step, the typing another");
    }

    #[test]
    fn an_unknown_key_or_object_is_refused() {
        let (mut e, id) = editor();
        assert!(!apply_edit(&mut e, &id, "weird", "1"));
        assert!(!apply_edit(&mut e, "nope", "name", "x"));
    }
}
