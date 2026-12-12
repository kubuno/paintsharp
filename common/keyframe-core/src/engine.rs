//! The interpolation engine, ported from the web editor (`web/src/keyframe/editor/engine.ts`): linear
//! interpolation, cubic-bezier easing and the value of an animated property at a frame.

use crate::layer::{Easing, Prop};

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn bezier_x(cx1: f64, cx2: f64, u: f64) -> f64 {
    3.0 * cx1 * u * (1.0 - u).powi(2) + 3.0 * cx2 * u * u * (1.0 - u) + u * u * u
}

fn bezier_y(cy1: f64, cy2: f64, u: f64) -> f64 {
    3.0 * cy1 * u * (1.0 - u).powi(2) + 3.0 * cy2 * u * u * (1.0 - u) + u * u * u
}

fn bezier_dx(cx1: f64, cx2: f64, u: f64) -> f64 {
    3.0 * cx1 * (1.0 - u).powi(2) - 6.0 * cx1 * u * (1.0 - u) + 3.0 * cx2 * (2.0 * u - 3.0 * u * u) + 3.0 * u * u
}

/// The curve parameter `u` whose x is `t` (Newton iterations, as the web does).
pub fn solve_bezier_t(cx1: f64, cx2: f64, t: f64) -> f64 {
    let mut u = t;
    for _ in 0..8 {
        let x = bezier_x(cx1, cx2, u) - t;
        let d = bezier_dx(cx1, cx2, u);
        if d.abs() < 1e-6 {
            break;
        }
        u -= x / d;
        u = u.clamp(0.0, 1.0);
    }
    u
}

/// The eased progress for the raw progress `t` in `0..=1`. `hold` is 0 (the value stays), `spring` is linear
/// (the web does not simulate springs either).
pub fn apply_easing(easing: &Easing, t: f64) -> f64 {
    match easing {
        Easing::Linear | Easing::Spring { .. } => t,
        Easing::Hold => 0.0,
        Easing::CubicBezier { cx1, cy1, cx2, cy2 } => {
            let u = solve_bezier_t(*cx1, *cx2, t);
            bezier_y(*cy1, *cy2, u)
        }
    }
}

/// The value of a numeric property at `frame`.
pub fn interpolate_num(prop: &Prop<f64>, frame: f64) -> f64 {
    let kfs = &prop.keyframes;
    let (Some(first), Some(last)) = (kfs.first(), kfs.last()) else { return prop.static_value };
    if frame <= first.frame {
        return first.value;
    }
    if frame >= last.frame {
        return last.value;
    }
    let mut i = 0;
    while i < kfs.len() - 1 && kfs[i + 1].frame <= frame {
        i += 1;
    }
    let (a, b) = (&kfs[i], &kfs[i + 1]);
    let t = (frame - a.frame) / (b.frame - a.frame);
    match a.interpolation.as_str() {
        "hold" => a.value,
        "linear" => lerp(a.value, b.value, t),
        _ => lerp(a.value, b.value, apply_easing(&a.easing, t)),
    }
}

/// The value of a colour property at `frame`: stepped like the web (the first keyframe's colour up to it, the
/// last keyframe's colour after it, no blending).
pub fn interpolate_str(prop: &Prop<String>, frame: f64) -> String {
    let kfs = &prop.keyframes;
    let (Some(first), Some(last)) = (kfs.first(), kfs.last()) else { return prop.static_value.clone() };
    if frame <= first.frame {
        first.value.clone()
    } else {
        last.value.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::Key;

    fn prop(kfs: &[(f64, f64, &str, Easing)]) -> Prop<f64> {
        let mut p = Prop::constant(7.0);
        for (i, (frame, value, interp, easing)) in kfs.iter().enumerate() {
            let mut k = Key::new(format!("k{i}"), *frame, *value);
            k.interpolation = interp.to_string();
            k.easing = easing.clone();
            p.keyframes.push(k);
        }
        p
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn without_keyframes_the_static_value_is_returned() {
        assert_eq!(interpolate_num(&prop(&[]), 10.0), 7.0);
    }

    #[test]
    fn before_and_after_the_keys_the_value_is_clamped() {
        let p = prop(&[(10.0, 1.0, "linear", Easing::Linear), (20.0, 5.0, "linear", Easing::Linear)]);
        assert_eq!(interpolate_num(&p, 0.0), 1.0);
        assert_eq!(interpolate_num(&p, 10.0), 1.0);
        assert_eq!(interpolate_num(&p, 20.0), 5.0);
        assert_eq!(interpolate_num(&p, 99.0), 5.0);
    }

    #[test]
    fn linear_interpolation_is_proportional() {
        let p = prop(&[(0.0, 0.0, "linear", Easing::Linear), (10.0, 100.0, "linear", Easing::Linear)]);
        assert!(close(interpolate_num(&p, 2.5), 25.0));
        assert!(close(interpolate_num(&p, 5.0), 50.0));
    }

    #[test]
    fn hold_keeps_the_left_value_until_the_next_key() {
        let p = prop(&[(0.0, 3.0, "hold", Easing::Hold), (10.0, 9.0, "linear", Easing::Linear)]);
        assert_eq!(interpolate_num(&p, 9.0), 3.0);
        assert_eq!(interpolate_num(&p, 10.0), 9.0);
        // A bezier key whose easing is `hold` also stays.
        let q = prop(&[(0.0, 3.0, "bezier", Easing::Hold), (10.0, 9.0, "linear", Easing::Linear)]);
        assert_eq!(interpolate_num(&q, 9.0), 3.0);
    }

    #[test]
    fn easing_curves_match_the_css_presets() {
        let presets: std::collections::HashMap<_, _> = Easing::presets().into_iter().collect();
        let at = |id: &str, t: f64| apply_easing(&presets[id], t);
        // Every curve starts at 0 and ends at 1 (except `hold`).
        for (id, e) in &presets {
            if *id == "hold" {
                assert_eq!(apply_easing(e, 0.7), 0.0);
                continue;
            }
            assert!(close(apply_easing(e, 0.0), 0.0), "{id} starts at 0");
            assert!(close(apply_easing(e, 1.0), 1.0), "{id} ends at 1");
        }
        assert!(close(at("linear", 0.3), 0.3));
        // The CSS ease-in-out is symmetric around the middle.
        assert!(close(at("ease_inout", 0.5), 0.5));
        assert!(at("ease_inout", 0.25) < 0.25 && at("ease_inout", 0.75) > 0.75);
        // Ease-in is slow at the start, ease-out fast.
        assert!(at("ease_in", 0.3) < 0.3);
        assert!(at("ease_out", 0.3) > 0.3);
        // Known CSS values: ease-in-out(0.25) ~ 0.129, ease(0.5) ~ 0.802.
        assert!((at("ease_inout", 0.25) - 0.1290).abs() < 5e-3);
        assert!((at("ease", 0.5) - 0.8024).abs() < 5e-3);
        // `back` overshoots 1 before settling.
        assert!(at("back", 0.8) > 1.0);
        // A spring is linear, like the web.
        assert_eq!(apply_easing(&Easing::Spring { tension: 1.0, friction: 1.0, mass: 1.0 }, 0.4), 0.4);
    }

    #[test]
    fn a_bezier_key_uses_its_easing_between_two_keys() {
        let p = prop(&[(0.0, 0.0, "bezier", Easing::ease_in_out()), (10.0, 100.0, "linear", Easing::Linear)]);
        let mid = interpolate_num(&p, 5.0);
        assert!(close(mid, 50.0));
        let quarter = interpolate_num(&p, 2.5);
        assert!(quarter < 25.0, "ease-in-out starts slowly: {quarter}");
    }

    #[test]
    fn colours_step_like_the_web() {
        let mut p = Prop::constant("#000000".to_string());
        p.keyframes.push(Key::new("a".into(), 5.0, "#ff0000".to_string()));
        p.keyframes.push(Key::new("b".into(), 15.0, "#00ff00".to_string()));
        assert_eq!(interpolate_str(&p, 0.0), "#ff0000");
        assert_eq!(interpolate_str(&p, 10.0), "#00ff00");
        assert_eq!(interpolate_str(&Prop::constant("#123456".to_string()), 3.0), "#123456");
    }
}
