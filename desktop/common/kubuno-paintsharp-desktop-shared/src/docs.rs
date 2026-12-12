//! What ties a [`Kind`] to its typed models: [`DocKind`] and its seven implementations.
//!
//! The models are the cores' (`common/<editor>-core`): the list row (`Summary`), the full document
//! (`Document`), the create body (`New`) and the save body (`Save`) of each editor.

use std::fmt::Debug;

use kubuno_paintsharp_apex_core::{ApexPageData, ApexProject, ApexProjectSummary, NewApexProject};
use kubuno_paintsharp_fonteditor_core::{FontDataSave, FontProject, FontProjectSummary, NewFontProject};
use kubuno_paintsharp_keyframe_core::{AnimData, Keyframe, KeyframeSummary, NewKeyframe};
use kubuno_paintsharp_layer_core::{LayerDoc, LayerDocSummary, LayerStructureSave, NewLayerDoc};
use kubuno_paintsharp_motion_core::{MotionProject, MotionSummary, NewMotionProject, TimelineData};
use kubuno_paintsharp_pdfwriter_core::{NewPdfDoc, PdfDoc, PdfDocSummary, PdfPageSave};
use kubuno_paintsharp_vertex_core::{NewVertexScene, VertexScene, VertexSceneSave, VertexSceneSummary};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::kind::Kind;
use crate::routes;
use crate::wire::{ApiResult, Error};

/// What a document list shows of one document, whatever its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocRow {
    pub id: String,
    pub title: String,
    /// The server's `updated_at` (RFC 3339).
    pub updated_at: String,
    /// A short language-neutral summary (`1920 x 1080`, `24 fps`, `12 glyphs`…).
    pub detail: String,
}

impl DocRow {
    /// `updated_at` for a list: `2026-12-01 10:00` (UTC, as the server sent it).
    pub fn modified_label(&self) -> String {
        modified_label(&self.updated_at)
    }
}

/// `2026-12-01T10:00:00.123Z` -> `2026-12-01 10:00`; anything shorter or malformed is returned as it is.
pub fn modified_label(updated_at: &str) -> String {
    let head: String = updated_at.chars().take(16).collect();
    if head.len() == 16 && head.as_bytes().get(10) == Some(&b'T') {
        head.replacen('T', " ", 1)
    } else {
        updated_at.to_string()
    }
}

/// A save request: the method and path to call and the JSON body to send.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveRequest {
    pub method: &'static str,
    pub path: String,
    pub body: Value,
}

fn to_body<T: Serialize>(v: &T) -> ApiResult<Value> {
    serde_json::to_value(v).map_err(|e| Error::Malformed(format!("cannot encode the save: {e}")))
}

/// A kind of document and its typed models.
pub trait DocKind: Send + Sync + 'static {
    const KIND: Kind;
    /// A row of the list.
    type Summary: DeserializeOwned + Clone + Debug + Send;
    /// The document as `GET /<collection>/:id` returns it.
    type Document: DeserializeOwned + Clone + Debug + Send;
    /// The body of the create request.
    type New: Serialize + Default;
    /// What the editor saves (the unit differs per kind: the whole structure, a page, the timeline…).
    type Save: Send;

    /// A create body that only names the document.
    fn new_titled(title: &str) -> Self::New;
    fn row(summary: &Self::Summary) -> DocRow;
    /// The title of an opened document.
    fn title_of(doc: &Self::Document) -> String;
    /// A one-line description of an opened document (for the placeholder until the editor exists).
    fn describe(doc: &Self::Document) -> String;
    /// The request that saves `save` into document `id`.
    fn save_request(id: &str, save: &Self::Save) -> ApiResult<SaveRequest>;
}

/// Layer: raster documents.
pub struct LayerDocs;

impl DocKind for LayerDocs {
    const KIND: Kind = Kind::Layer;
    type Summary = LayerDocSummary;
    type Document = LayerDoc;
    type New = NewLayerDoc;
    type Save = LayerStructureSave;

    fn new_titled(title: &str) -> NewLayerDoc {
        NewLayerDoc::titled(title)
    }
    fn row(s: &LayerDocSummary) -> DocRow {
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} x {}", s.width, s.height) }
    }
    fn title_of(d: &LayerDoc) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &LayerDoc) -> String {
        format!("{} x {} px, {} dpi, {}, {} layers", d.summary.width, d.summary.height, d.dpi, d.summary.color_mode, d.layer_total())
    }
    fn save_request(id: &str, save: &LayerStructureSave) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::layer_structure(id), body: to_body(save)? })
    }
}

/// What Apex saves: the content of one page of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct ApexPageSaveRequest {
    pub page_id: String,
    pub data: ApexPageData,
}

/// Apex: vector projects.
pub struct ApexProjects;

impl DocKind for ApexProjects {
    const KIND: Kind = Kind::Apex;
    type Summary = ApexProjectSummary;
    type Document = ApexProject;
    type New = NewApexProject;
    type Save = ApexPageSaveRequest;

    fn new_titled(title: &str) -> NewApexProject {
        NewApexProject { title: Some(title.to_string()) }
    }
    fn row(s: &ApexProjectSummary) -> DocRow {
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: String::new() }
    }
    fn title_of(d: &ApexProject) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &ApexProject) -> String {
        format!("{} pages", d.pages.len())
    }
    fn save_request(id: &str, save: &ApexPageSaveRequest) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::apex_page_data(id, &save.page_id), body: to_body(&save.data)? })
    }
}

/// Vertex: 3D scenes.
pub struct VertexScenes;

impl DocKind for VertexScenes {
    const KIND: Kind = Kind::Vertex;
    type Summary = VertexSceneSummary;
    type Document = VertexScene;
    type New = NewVertexScene;
    type Save = VertexSceneSave;

    fn new_titled(title: &str) -> NewVertexScene {
        NewVertexScene { title: Some(title.to_string()), description: None }
    }
    fn row(s: &VertexSceneSummary) -> DocRow {
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} vertices, {} faces", s.vertex_count, s.face_count) }
    }
    fn title_of(d: &VertexScene) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &VertexScene) -> String {
        format!("{} objects, {} vertices, {} faces", d.root_children().len(), d.summary.vertex_count, d.summary.face_count)
    }
    fn save_request(id: &str, save: &VertexSceneSave) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PATCH", path: routes::vertex_scene(id), body: to_body(save)? })
    }
}

/// Keyframe: 2D animations.
pub struct KeyframeAnimations;

impl DocKind for KeyframeAnimations {
    const KIND: Kind = Kind::Keyframe;
    type Summary = KeyframeSummary;
    type Document = Keyframe;
    type New = NewKeyframe;
    type Save = AnimData;

    fn new_titled(title: &str) -> NewKeyframe {
        NewKeyframe { title: Some(title.to_string()), composition: None }
    }
    fn row(s: &KeyframeSummary) -> DocRow {
        let c = &s.composition;
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} x {}, {} fps", c.width, c.height, c.fps) }
    }
    fn title_of(d: &Keyframe) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &Keyframe) -> String {
        let c = &d.summary.composition;
        format!("{} x {}, {} fps, {} frames, {} layers", c.width, c.height, c.fps, c.duration_frames, d.anim_data.layers.len())
    }
    fn save_request(id: &str, save: &AnimData) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::keyframe_data(id), body: to_body(save)? })
    }
}

/// Motion: video projects.
pub struct MotionProjects;

impl DocKind for MotionProjects {
    const KIND: Kind = Kind::Motion;
    type Summary = MotionSummary;
    type Document = MotionProject;
    type New = NewMotionProject;
    type Save = TimelineData;

    fn new_titled(title: &str) -> NewMotionProject {
        NewMotionProject { title: Some(title.to_string()), composition: None }
    }
    fn row(s: &MotionSummary) -> DocRow {
        let c = &s.composition;
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} x {}, {} fps", c.width, c.height, c.fps) }
    }
    fn title_of(d: &MotionProject) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &MotionProject) -> String {
        let c = &d.summary.composition;
        format!("{} x {}, {} fps, {} tracks, {} clips", c.width, c.height, c.fps, d.timeline_data.tracks.len(), d.timeline_data.clip_count())
    }
    fn save_request(id: &str, save: &TimelineData) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::motion_timeline(id), body: to_body(save)? })
    }
}

/// What PdfWriter saves: the annotations of one page (1-based number).
#[derive(Debug, Clone, PartialEq)]
pub struct PdfPageSaveRequest {
    pub page_number: u32,
    pub page: PdfPageSave,
}

/// PdfWriter: PDF documents.
pub struct PdfDocs;

impl DocKind for PdfDocs {
    const KIND: Kind = Kind::PdfWriter;
    type Summary = PdfDocSummary;
    type Document = PdfDoc;
    type New = NewPdfDoc;
    type Save = PdfPageSaveRequest;

    fn new_titled(title: &str) -> NewPdfDoc {
        NewPdfDoc { title: Some(title.to_string()), ..NewPdfDoc::default() }
    }
    fn row(s: &PdfDocSummary) -> DocRow {
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} pages", s.page_count) }
    }
    fn title_of(d: &PdfDoc) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &PdfDoc) -> String {
        format!("{} pages{}", d.pages.len(), if d.has_source() { ", imported PDF" } else { "" })
    }
    fn save_request(id: &str, save: &PdfPageSaveRequest) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::pdf_page(id, save.page_number), body: to_body(&save.page)? })
    }
}

/// FontEditor: font projects.
pub struct FontProjects;

impl DocKind for FontProjects {
    const KIND: Kind = Kind::FontEditor;
    type Summary = FontProjectSummary;
    type Document = FontProject;
    type New = NewFontProject;
    type Save = FontDataSave;

    fn new_titled(title: &str) -> NewFontProject {
        NewFontProject { title: Some(title.to_string()) }
    }
    fn row(s: &FontProjectSummary) -> DocRow {
        DocRow { id: s.id.clone(), title: s.title.clone(), updated_at: s.updated_at.clone(), detail: format!("{} glyphs", s.glyph_count) }
    }
    fn title_of(d: &FontProject) -> String {
        d.summary.title.clone()
    }
    fn describe(d: &FontProject) -> String {
        format!("{} {}, {} glyphs, {} units per em", d.data.family_name, d.data.style_name, d.data.glyph_count(), d.data.units_per_em)
    }
    fn save_request(id: &str, save: &FontDataSave) -> ApiResult<SaveRequest> {
        Ok(SaveRequest { method: "PUT", path: routes::font_data(id), body: to_body(save)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_layer_core::LayerStructureItem;
    use serde_json::json;

    #[test]
    fn the_modified_label_trims_the_rfc3339_stamp() {
        assert_eq!(modified_label("2026-12-01T10:00:00.123Z"), "2026-12-01 10:00");
        assert_eq!(modified_label("2026-12-01T10:00:00+00:00"), "2026-12-01 10:00");
        assert_eq!(modified_label(""), "");
        assert_eq!(modified_label("yesterday"), "yesterday");
    }

    #[test]
    fn each_kind_saves_with_the_method_and_body_the_server_takes() {
        let layer = LayerStructureSave { layers_structure: vec![LayerStructureItem::raster("l", "Fond")], layer_count: Some(1) };
        let r = LayerDocs::save_request("d", &layer).expect("layer");
        assert_eq!((r.method, r.path.as_str()), ("PUT", "/api/v1/paintsharp/layer-docs/d/structure"));
        assert_eq!(r.body["layer_count"], 1);

        let r = ApexProjects::save_request("p", &ApexPageSaveRequest { page_id: "g".into(), data: ApexPageData::with_artboard("a") }).expect("apex");
        assert_eq!(r.path, "/api/v1/paintsharp/vectors/p/pages/g/data");
        assert!(r.body["artboards"].is_array());

        let r = VertexScenes::save_request("s", &VertexSceneSave { scene_json: Some(json!({})), ..Default::default() }).expect("vertex");
        assert_eq!((r.method, r.path.as_str()), ("PATCH", "/api/v1/paintsharp/scenes/s"));

        let r = KeyframeAnimations::save_request("a", &AnimData::default()).expect("keyframe");
        assert_eq!((r.method, r.body), ("PUT", json!({ "layers": [], "bones": [] })));

        let r = MotionProjects::save_request("m", &TimelineData::default()).expect("motion");
        assert_eq!(r.path, "/api/v1/paintsharp/video-projects/m/timeline");

        let page = PdfPageSave { annotations: vec![], form_data: None, rotation: Some(90) };
        let r = PdfDocs::save_request("p", &PdfPageSaveRequest { page_number: 2, page }).expect("pdf");
        assert_eq!((r.path.as_str(), r.body["rotation"].clone()), ("/api/v1/paintsharp/pdf-docs/p/pages/2", json!(90)));

        let r = FontProjects::save_request("f", &FontDataSave::of(kubuno_paintsharp_fonteditor_core::FontData::empty("A"))).expect("font");
        assert_eq!((r.path.as_str(), r.body["glyph_count"].clone()), ("/api/v1/paintsharp/fonts/f/data", json!(0)));
    }

    #[test]
    fn a_list_row_carries_a_neutral_summary() {
        let s: LayerDocSummary = serde_json::from_value(json!({ "id": "d", "title": "Poster", "width": 800, "height": 600, "updated_at": "2026-12-01T10:00:00Z" })).expect("row");
        let row = LayerDocs::row(&s);
        assert_eq!((row.title.as_str(), row.detail.as_str(), row.modified_label().as_str()), ("Poster", "800 x 600", "2026-12-01 10:00"));
    }
}
