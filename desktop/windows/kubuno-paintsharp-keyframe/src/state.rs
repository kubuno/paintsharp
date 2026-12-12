//! The editing session shared by the window's custom controls (stage, timeline) and its panels.
//!
//! Windows controls are built by the view from their `.kbview` (they cannot be handed the document), and every
//! piece of the window is driven from the one UI thread, so the open [`Editor`] lives in a thread-local cell.
//! The controls read it while painting and write it while handling input; they never hold a borrow across an
//! event they raise.

use std::cell::RefCell;

use kubuno_paintsharp_keyframe_core::Editor;

thread_local! {
    static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
}

/// Installs the open document's session.
pub fn install(editor: Editor) {
    EDITOR.with(|e| *e.borrow_mut() = Some(editor));
}

/// Whether a document is open.
pub fn is_open() -> bool {
    EDITOR.with(|e| e.borrow().is_some())
}

/// Reads the session; `None` when no document is open.
pub fn with<R>(f: impl FnOnce(&Editor) -> R) -> Option<R> {
    EDITOR.with(|e| e.borrow().as_ref().map(f))
}

/// Edits the session; `None` when no document is open.
pub fn with_mut<R>(f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
    EDITOR.with(|e| e.borrow_mut().as_mut().map(f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_keyframe_core::file::new_document;

    #[test]
    fn the_session_is_shared_on_a_thread() {
        assert!(with(|_| ()).is_none());
        install(Editor::new(new_document("T", 1), 1));
        assert!(is_open());
        with_mut(|e| e.set_frame(7.0));
        assert_eq!(with(|e| e.frame), Some(7.0));
    }
}
