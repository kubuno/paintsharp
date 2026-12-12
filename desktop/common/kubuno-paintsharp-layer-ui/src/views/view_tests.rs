//! Tests over the views themselves (`layer_window.kbview`, the dialog and the user controls) and their resources:
//! the views compile, every icon they name is embedded, every `{Res}` and every `Resources::key()` of the code
//! exists in both languages, and the ribbon's tabs and the tool rail follow the web editor.

use kubuno_desktop::views::ast::{AstNode, Document, Element};
use kubuno_desktop::views::syntax::parse;

const WINDOW: &str = include_str!("layer_window.kbview");
const VIEWS: &[(&str, &str)] = &[
    ("layer_window", include_str!("layer_window.kbview")),
    ("new_document_dialog", include_str!("new_document_dialog.kbview")),
    ("documents_page", include_str!("../pages/documents_page.kbcontrol")),
    ("options_bar", include_str!("../pages/options_bar.kbcontrol")),
    ("layers_panel", include_str!("../pages/layers_panel.kbcontrol")),
    ("backstage_info", include_str!("../pages/backstage_info.kbcontrol")),
];
const SOURCES: &[(&str, &str)] = &[
    ("layer_window.rs", include_str!("layer_window.rs")),
    ("new_document_dialog.rs", include_str!("new_document_dialog.rs")),
    ("layers_panel.rs", include_str!("../pages/layers_panel.rs")),
    ("options_bar.rs", include_str!("../pages/options_bar.rs")),
    ("documents_page.rs", include_str!("../pages/documents_page.rs")),
    ("layer_canvas.rs", include_str!("../controls/layer_canvas.rs")),
    ("tool_rail.rs", include_str!("../controls/tool_rail.rs")),
];
const RES_EN: &str = include_str!("../resources/resources.kbres");
const RES_FR: &str = include_str!("../resources/resources.fr.kbres");

fn elements(text: &str) -> Vec<Element> {
    let parsed = parse(text);
    let root = Document::cast(parsed.syntax()).and_then(|d| d.root_element()).expect("a root element");
    root.syntax().descendants().filter_map(Element::cast).collect()
}

fn attr(e: &Element, name: &str) -> Option<String> {
    e.attribute(name).and_then(|a| a.value())
}

fn resource_keys(text: &str) -> Vec<String> {
    elements(text).iter().filter_map(|e| attr(e, "Name")).collect()
}

fn compiles(name: &str, text: &str) {
    let mut rt = kubuno_desktop::views::runtime::Runtime::new();
    assert!(rt.reload_from_text(text), "{name}: {:#?}", rt.diagnostics());
}

#[test]
fn the_window_view_compiles() {
    // The view's own controls register when the library is linked (this test binary).
    let _ = (crate::LayerCanvas::default(), crate::LayerList::default(), crate::ToolRail::default());
    compiles("layer_window", WINDOW);
}

#[test]
fn the_dialog_and_the_user_controls_compile() {
    for (name, text) in VIEWS.iter().filter(|(n, _)| *n != "layer_window") {
        compiles(name, text);
    }
}

#[test]
fn every_declared_icon_exists_in_the_asset_files() {
    let names: Vec<String> = kubuno_drive_desktop_app_controls::themed_icon::catalog().into_iter().map(|e| e.name.to_string()).collect();
    let mut wanted: Vec<(String, String)> = Vec::new();
    for (view, text) in VIEWS {
        for e in elements(text) {
            for a in ["SmallIcon", "LargeIcon", "Icon"] {
                if let Some(icon) = attr(&e, a).filter(|i| !i.starts_with('{') && !i.is_empty()) {
                    wanted.push((view.to_string(), icon));
                }
            }
        }
    }
    // The icons the custom controls paint by name.
    for (_, icon, _) in crate::controls::tool_rail::TOOLS {
        wanted.push(("tool_rail".into(), icon.to_string()));
    }
    for icon in ["Eye", "EyeOff", "Lock", "LockOpen", "Folder"] {
        wanted.push(("layer_list".into(), icon.into()));
    }
    for (view, icon) in wanted {
        assert!(names.contains(&icon), "{view}: the icon `{icon}` is not embedded");
    }
}

fn used_keys(text: &str, open: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(open) {
        let after = &rest[i + open.len()..];
        let key: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        keys.push(key);
        rest = after;
    }
    keys
}

#[test]
fn every_resource_the_views_name_exists_in_both_languages() {
    let (en, fr) = (resource_keys(RES_EN), resource_keys(RES_FR));
    for (view, text) in VIEWS {
        for key in used_keys(text, "{Res ") {
            assert!(en.contains(&key), "{view}: `{key}` is missing from resources.kbres");
            assert!(fr.contains(&key) || key == "app_icon", "{view}: `{key}` is missing from resources.fr.kbres");
        }
    }
    for (file, text) in SOURCES {
        for key in used_keys(text, "Resources::") {
            if key.is_empty() {
                continue;
            }
            assert!(en.contains(&key), "{file}: `Resources::{key}` is missing from resources.kbres");
            assert!(fr.contains(&key), "{file}: `Resources::{key}` is missing from resources.fr.kbres");
        }
    }
}

#[test]
fn both_languages_have_the_same_strings() {
    let (mut en, mut fr) = (resource_keys(RES_EN), resource_keys(RES_FR));
    en.sort();
    fr.sort();
    let only_en: Vec<_> = en.iter().filter(|k| !fr.contains(k) && *k != "app_icon").collect();
    let only_fr: Vec<_> = fr.iter().filter(|k| !en.contains(k)).collect();
    assert!(only_en.is_empty() && only_fr.is_empty(), "only in English: {only_en:?}, only in French: {only_fr:?}");
}

#[test]
fn the_ribbon_tabs_and_the_shortcuts_are_declared() {
    let tabs: Vec<String> = elements(WINDOW).iter().filter(|e| e.name().as_deref() == Some("RibbonTab")).filter_map(|e| attr(e, "x:Name")).collect();
    assert_eq!(tabs, ["tab_home", "tab_view"]);
    let shortcuts: Vec<String> = elements(WINDOW).iter().filter(|e| e.name().as_deref() == Some("Command")).filter_map(|e| attr(e, "Shortcut")).collect();
    for wanted in ["Ctrl+S", "Ctrl+Z", "Ctrl+Y", "Ctrl+N", "Ctrl+O", "Ctrl+A", "Ctrl+D", "Delete", "Alt+Backspace"] {
        assert!(shortcuts.iter().any(|s| s == wanted), "the shortcut {wanted} is not declared");
    }
}
