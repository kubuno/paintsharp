//! Opening and saving a video project: from the server (through the shared session) or from a local `.kbmot`
//! file (`--file`), into and from the engine's editing session ([`Editor`]).
//!
//! The server keeps the timeline in a `.kbmot` file of Drive (`PUT /video-projects/:id/timeline`) and the
//! composition, render settings and media in database rows; a local file holds the timeline and, when it has them,
//! those too (see `kubuno_paintsharp_motion_core::file`).

use std::path::{Path, PathBuf};

use kubuno_paintsharp_desktop_shared::{routes, ApiResult, Error, Kind};
use kubuno_paintsharp_motion_core::media::media_from_answer;
use kubuno_paintsharp_motion_core::{Editor, MotionFile, Timeline};

use crate::library::{self, Session};

/// Where an open project lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A project of the server (its id).
    Server(String),
    /// A local `.kbmot` file.
    File(PathBuf),
}

/// What opening a project may fail with (a server error, or a file problem).
#[derive(Debug, Clone, PartialEq)]
pub enum OpenError {
    Api(Error),
    File(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Api(e) => e.fmt(f),
            OpenError::File(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for OpenError {}

impl From<Error> for OpenError {
    fn from(e: Error) -> Self {
        OpenError::Api(e)
    }
}

/// Reads video project `id` from the server: its row, timeline and render settings, and its media list (a media
/// list that cannot be read leaves the bin to what the clips name).
pub fn open_server(session: &Session, id: &str, seed: u64) -> ApiResult<Editor> {
    let lib = library::library(session);
    let doc = lib.get(id)?;
    let timeline = Timeline::from_data(&doc.timeline_data).map_err(|e| Error::Malformed(format!("the timeline is unreadable: {e}")))?;
    let media = match lib.get_json(&routes::item(Kind::Motion, id, "/media")) {
        Ok(answer) => media_from_answer(&answer),
        Err(e) => {
            tracing::warn!("[motion] the media list could not be read: {e}");
            Vec::new()
        }
    };
    Ok(Editor::new(&doc.summary.title, doc.summary.composition, doc.render_settings, timeline, media, seed))
}

/// Saves the timeline of `editor` into server project `id`.
pub fn save_server(session: &Session, id: &str, editor: &Editor) -> ApiResult<()> {
    library::library(session).save(id, &editor.timeline.to_data())
}

/// The name a file shows when it has no title of its own: its file name without the extension.
pub fn title_of_path(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads a local `.kbmot` file.
pub fn open_file(path: &Path, seed: u64) -> Result<Editor, OpenError> {
    let text = std::fs::read_to_string(path).map_err(|e| OpenError::File(format!("{}: {e}", path.display())))?;
    let file = MotionFile::parse(&text).map_err(|e| OpenError::File(format!("{}: {e}", path.display())))?;
    Ok(file.into_editor(&title_of_path(path), seed))
}

/// Writes `editor` to a local `.kbmot` file, through a temporary file so a failed write never truncates the
/// project.
pub fn save_file(path: &Path, editor: &Editor) -> Result<(), String> {
    let text = MotionFile::of_editor(editor).to_text().map_err(|e| e.to_string())?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        // Do not leave the temporary file behind.
        drop(std::fs::remove_file(&tmp));
        format!("{}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_desktop_shared::{Response, Wire};
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(String, String, Option<Value>)>>>;

    type Answer = Box<dyn Fn(&str, &str) -> Response + Send + Sync>;

    struct Canned {
        seen: Seen,
        answer: Answer,
    }

    impl Wire for Canned {
        fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response> {
            if let Ok(mut seen) = self.seen.lock() {
                seen.push((method.to_string(), path.to_string(), body.cloned()));
            }
            Ok((self.answer)(method, path))
        }
    }

    fn timeline() -> Value {
        json!({
            "tracks": [
                { "id": "tv", "type": "video", "name": "Video", "muted": false, "locked": false, "height": 48,
                  "clips": [ { "id": "c1", "mediaId": "m1", "trackId": "tv", "startFrame": 0, "endFrame": 100, "inPoint": 0, "outPoint": 100, "speed": 1, "volume": 1, "effects": [], "fadeIn": 5, "mystery": true } ] },
                { "id": "ts", "type": "subtitle", "name": "Titles", "muted": false, "locked": false, "height": 48,
                  "clips": [ { "id": "c2", "mediaId": "", "trackId": "ts", "startFrame": 10, "endFrame": 85, "inPoint": 0, "outPoint": 75, "speed": 1, "volume": 1, "effects": [],
                               "text": { "content": "Hi", "fontSize": 72, "fontFamily": "sans-serif", "color": "#ffffff", "align": "center", "bold": true, "italic": false, "x": 0, "y": 0, "strokeColor": "#000000", "strokeWidth": 5 } } ] }
            ],
            "markers": [ { "id": "k", "frame": 40, "label": "L", "color": "#fff" } ]
        })
    }

    fn server() -> (Session, Seen) {
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));
        let answer = |method: &str, path: &str| -> Response {
            match (method, path) {
                ("GET", "/api/v1/paintsharp/video-projects/p1") => Response::json(
                    200,
                    &json!({
                        "id": "p1", "owner_id": "u", "title": "Trailer",
                        "composition": { "width": 1280, "height": 720, "fps": 30, "duration_frames": 300, "sample_rate": 48000, "channels": 2, "color_space": "rec709" },
                        "thumbnail_path": null, "thumbnail_dirty": false, "is_trashed": false, "updated_at": "x", "created_at": "y",
                        "file_id": "f1", "last_edited_by": null, "timeline_data": timeline(), "render_settings": { "codec": "h264" }
                    }),
                ),
                ("GET", "/api/v1/paintsharp/video-projects/p1/media") => Response::json(
                    200,
                    &json!({ "media": [ { "id": "m1", "project_id": "p1", "owner_id": "u", "original_name": "intro.mp4", "mime_type": "video/mp4", "size_bytes": 1048576, "probe_data": { "duration": 3.5 }, "status": "ready", "thumbnails_path": null } ] }),
                ),
                ("PUT", "/api/v1/paintsharp/video-projects/p1/timeline") => Response::json(200, &json!({ "ok": true })),
                _ => Response::json(404, &json!({ "error": "NOT_FOUND", "message": path })),
            }
        };
        (Session::with_wire(Arc::new(Canned { seen: seen.clone(), answer: Box::new(answer) })), seen)
    }

    #[test]
    fn a_server_project_opens_with_its_media_and_saves_back_what_the_web_would() {
        let (session, seen) = server();
        let mut editor = open_server(&session, "p1", 3).expect("open");
        assert_eq!((editor.title.as_str(), editor.composition.width, editor.fps()), ("Trailer", 1280, 30.0));
        assert_eq!(editor.timeline.clip_count(), 2);
        assert_eq!(editor.media.len(), 1);
        assert_eq!(editor.media[0].original_name, "intro.mp4");
        assert_eq!(editor.media[0].duration_seconds(), Some(3.5));
        // Untouched: the save body is the document the server returned.
        save_server(&session, "p1", &editor).expect("save");
        // Edited: the unknown fields of the clip and the markers are still in the body.
        editor.select(Some("c1"));
        editor.set_playhead(40.0);
        assert!(editor.split_at_playhead());
        save_server(&session, "p1", &editor).expect("save again");
        let seen = seen.lock().expect("lock");
        let puts: Vec<&(String, String, Option<Value>)> = seen.iter().filter(|(m, _, _)| m == "PUT").collect();
        assert_eq!(puts.len(), 2);
        assert_eq!(puts[0].2.as_ref(), Some(&timeline()));
        let body = puts[1].2.as_ref().expect("body");
        assert_eq!(body["tracks"][0]["clips"].as_array().map(Vec::len), Some(2));
        assert_eq!(body["tracks"][0]["clips"][0]["mystery"], true);
        assert_eq!(body["tracks"][0]["clips"][1]["mystery"], true);
        assert_eq!(body["markers"], timeline()["markers"]);
    }

    #[test]
    fn a_missing_project_does_not_open() {
        let (session, _) = server();
        assert_eq!(open_server(&session, "nope", 1).err(), Some(Error::NotFound));
    }

    #[test]
    fn a_media_list_that_fails_leaves_the_bin_to_the_clips() {
        let session = Session::with_wire(Arc::new(Canned {
            seen: Arc::new(Mutex::new(Vec::new())),
            answer: Box::new(|_, path| {
                if path.ends_with("/media") {
                    Response::json(500, &json!({ "error": "X", "message": "boom" }))
                } else {
                    Response::json(
                        200,
                        &json!({ "id": "p1", "title": "T", "composition": { "width": 100, "height": 100, "fps": 25, "duration_frames": 10 }, "timeline_data": timeline() }),
                    )
                }
            }),
        }));
        let editor = open_server(&session, "p1", 1).expect("open");
        assert_eq!(editor.media.len(), 1, "m1 is named by a clip");
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("kubuno-motion-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_local_file_opens_edits_saves_and_reopens() {
        let path = temp_path("project.kbmot");
        let text = json!({ "version": 1, "timeline_data": timeline(), "keep": [1, 2] }).to_string();
        std::fs::write(&path, text).expect("write");
        let mut editor = open_file(&path, 1).expect("open");
        assert_eq!(editor.title, title_of_path(&path));
        editor.select(Some("c2"));
        editor.set_selected_start(20.0);
        save_file(&path, &editor).expect("save");
        assert!(!PathBuf::from(format!("{}.tmp", path.display())).exists());
        let reopened = open_file(&path, 2).expect("reopen");
        assert_eq!(reopened.timeline, editor.timeline);
        assert_eq!(reopened.timeline.clip("c2").map(|c| c.start_frame), Some(20.0));
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(v["keep"], json!([1, 2]));
        assert_eq!(v["timeline_data"]["tracks"][0]["clips"][0], timeline()["tracks"][0]["clips"][0]);
        drop(std::fs::remove_file(&path));
    }

    #[test]
    fn file_problems_name_the_file() {
        let missing = temp_path("missing.kbmot");
        let e = open_file(&missing, 1).err().expect("error");
        assert!(matches!(&e, OpenError::File(m) if m.contains("missing.kbmot")), "{e}");
        let bad = temp_path("bad.kbmot");
        std::fs::write(&bad, "not json").expect("write");
        assert!(matches!(open_file(&bad, 1), Err(OpenError::File(m)) if m.contains("not JSON")));
        drop(std::fs::remove_file(&bad));
    }
}
