//! Wavefront OBJ export of the visible objects, in world space, with a minimal MTL (diffuse colour and opacity).

use std::fmt::Write;

use crate::geometry::Prim;
use crate::math::{parse_hex_color, Mat4, Vec3};
use crate::render::Renderer;
use crate::scene::SceneObject;

/// The OBJ and MTL texts of `objects` (hidden objects and containers are skipped). `mtl_name` is the file name
/// the OBJ's `mtllib` line refers to.
pub fn export_obj(renderer: &mut Renderer, objects: &[SceneObject], mtl_name: &str) -> (String, String) {
    let mut obj = String::new();
    let mut mtl = String::new();
    let _ = writeln!(obj, "# Kubuno Vertex");
    let _ = writeln!(obj, "mtllib {mtl_name}");
    let mut offset = 1usize;
    let mut used_names: Vec<String> = Vec::new();
    for o in objects.iter().filter(|o| o.visible && o.prim() != Prim::Container) {
        let mesh = renderer.mesh_of(o);
        if mesh.indices.is_empty() {
            continue;
        }
        let model = o.model_matrix();
        let normal_m = model.inverse_affine().map_or(Mat4::IDENTITY, |i| i.transpose());
        let mirrored = model.determinant3() < 0.0;
        let mat = unique(&mut used_names, &sanitize(&o.name, &o.id));
        let _ = writeln!(obj, "o {mat}");
        let _ = writeln!(obj, "usemtl {mat}");
        for p in &mesh.positions {
            let w = model.transform_point(Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64));
            let _ = writeln!(obj, "v {} {} {}", num(w.x), num(w.y), num(w.z));
        }
        for n in &mesh.normals {
            let w = normal_m.transform_dir(Vec3::new(n[0] as f64, n[1] as f64, n[2] as f64)).normalized();
            let _ = writeln!(obj, "vn {} {} {}", num(w.x), num(w.y), num(w.z));
        }
        for t in mesh.indices.chunks_exact(3) {
            let ix = |i: u32| offset + i as usize;
            let order = if mirrored { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] };
            let _ = writeln!(obj, "f {0}//{0} {1}//{1} {2}//{2}", ix(order[0]), ix(order[1]), ix(order[2]));
        }
        offset += mesh.positions.len();
        let c = parse_hex_color(o.color_or_default()).unwrap_or([160, 190, 230]);
        let _ = writeln!(mtl, "newmtl {mat}");
        let _ = writeln!(mtl, "Kd {:.4} {:.4} {:.4}", c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0);
        let _ = writeln!(mtl, "d {:.3}\n", o.opacity_or_one());
    }
    (obj, mtl)
}

fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".to_string() } else { s.to_string() }
}

fn sanitize(name: &str, fallback: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if s.is_empty() { fallback.to_string() } else { s }
}

fn unique(used: &mut Vec<String>, base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while used.contains(&name) {
        name = format!("{base}_{n}");
        n += 1;
    }
    used.push(name.clone());
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visible_box_exports_world_vertices_faces_and_a_material() {
        let mut o = SceneObject::new("a", "My Box", Prim::Box);
        o.position = [10.0, 0.0, 0.0];
        o.color = Some("#ff0000".into());
        let mut hidden = SceneObject::new("h", "Hidden", Prim::Box);
        hidden.visible = false;
        let (obj, mtl) = export_obj(&mut Renderer::new(), &[o, hidden], "scene.mtl");
        assert!(obj.contains("mtllib scene.mtl") && obj.contains("o My_Box") && !obj.contains("Hidden"));
        // A display-resolution box is 24 vertices and 12 triangles; the first vertex is moved by the position.
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 24);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 12);
        let first = obj.lines().find(|l| l.starts_with("v ")).expect("v");
        assert!(first.starts_with("v 10.") || first.starts_with("v 9."), "{first}");
        assert!(mtl.contains("newmtl My_Box") && mtl.contains("Kd 1.0000 0.0000 0.0000"));
    }

    #[test]
    fn two_objects_get_distinct_names_and_continuing_indices() {
        let a = SceneObject::new("a", "Same", Prim::Plane);
        let b = SceneObject::new("b", "Same", Prim::Plane);
        let (obj, _) = export_obj(&mut Renderer::new(), &[a, b], "x.mtl");
        assert!(obj.contains("o Same\n") && obj.contains("o Same_2\n"));
        // The second plane (4 vertices) indexes from 5.
        assert!(obj.lines().filter(|l| l.starts_with("f ")).any(|l| l.contains("5//5") || l.contains("6//6")));
    }
}
