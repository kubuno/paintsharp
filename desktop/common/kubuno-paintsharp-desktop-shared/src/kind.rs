//! The seven document kinds of Paintsharp.

/// A kind of Paintsharp document, one per editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Raster images (`.kblay`).
    Layer,
    /// Vector projects (`.kbvec`).
    Apex,
    /// 3D scenes (`.kbscn`).
    Vertex,
    /// 2D animations (`.kbanm`).
    Keyframe,
    /// Video projects (`.kbmot`).
    Motion,
    /// PDF documents (`.kbpdf`).
    PdfWriter,
    /// Font projects (`.kbfnt`).
    FontEditor,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Layer, Kind::Apex, Kind::Vertex, Kind::Keyframe, Kind::Motion, Kind::PdfWriter, Kind::FontEditor];

    /// The editor's id: the last segment of its web route (`/paintsharp/layer`).
    pub fn id(self) -> &'static str {
        match self {
            Kind::Layer => "layer",
            Kind::Apex => "apex",
            Kind::Vertex => "vertex",
            Kind::Keyframe => "keyframe",
            Kind::Motion => "motion",
            Kind::PdfWriter => "pdfwriter",
            Kind::FontEditor => "fonteditor",
        }
    }

    /// The editor's display name.
    pub fn display_name(self) -> &'static str {
        match self {
            Kind::Layer => "Layer",
            Kind::Apex => "Apex",
            Kind::Vertex => "Vertex",
            Kind::Keyframe => "Keyframe",
            Kind::Motion => "Motion",
            Kind::PdfWriter => "PdfWriter",
            Kind::FontEditor => "FontEditor",
        }
    }

    /// The editor with this id (case-insensitive).
    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id().eq_ignore_ascii_case(id))
    }

    /// The server collection the documents of this kind live at (`/layer-docs`, `/vectors`, `/scenes`,
    /// `/animations`, `/video-projects`, `/pdf-docs`, `/fonts`), without the slash.
    pub fn collection(self) -> &'static str {
        match self {
            Kind::Layer => "layer-docs",
            Kind::Apex => "vectors",
            Kind::Vertex => "scenes",
            Kind::Keyframe => "animations",
            Kind::Motion => "video-projects",
            Kind::PdfWriter => "pdf-docs",
            Kind::FontEditor => "fonts",
        }
    }

    /// The kind whose collection is `collection`.
    pub fn from_collection(collection: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.collection() == collection)
    }

    /// The key of the list answer (`{ "<key>": [...] }`): the server is not uniform.
    pub fn list_key(self) -> &'static str {
        match self {
            Kind::Layer | Kind::PdfWriter => "documents",
            Kind::Apex | Kind::Motion | Kind::FontEditor => "projects",
            Kind::Vertex => "scenes",
            Kind::Keyframe => "animations",
        }
    }

    /// The file extension of the kind's Drive file.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Layer => "kblay",
            Kind::Apex => "kbvec",
            Kind::Vertex => "kbscn",
            Kind::Keyframe => "kbanm",
            Kind::Motion => "kbmot",
            Kind::PdfWriter => "kbpdf",
            Kind::FontEditor => "kbfnt",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_found_back_by_its_id_and_its_collection() {
        for k in Kind::ALL {
            assert_eq!(Kind::from_id(k.id()), Some(k));
            assert_eq!(Kind::from_collection(k.collection()), Some(k));
        }
        assert_eq!(Kind::from_id("PdfWriter"), Some(Kind::PdfWriter));
        assert_eq!(Kind::from_id("photoshop"), None);
    }

    #[test]
    fn the_collections_and_list_keys_are_the_servers() {
        assert_eq!(Kind::Apex.collection(), "vectors");
        assert_eq!(Kind::Apex.list_key(), "projects");
        assert_eq!(Kind::Motion.collection(), "video-projects");
        assert_eq!(Kind::Layer.list_key(), "documents");
        assert_eq!(Kind::Vertex.list_key(), "scenes");
        assert_eq!(Kind::Keyframe.list_key(), "animations");
    }
}
