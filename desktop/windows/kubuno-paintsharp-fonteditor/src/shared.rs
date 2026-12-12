//! The editing session every control of the window shows. The window runs on one UI thread, and the controls are
//! built by the view loader (`Default`), so the session lives in a thread-local the controls reach directly
//! instead of being handed to each of them.

use std::cell::RefCell;

use kubuno_paintsharp_fonteditor_core::{FontData, FontSession};

thread_local! {
    static SESSION: RefCell<FontSession> = RefCell::new(FontSession::new(FontData::empty("Untitled")));
}

/// Runs `f` on the session. Never call it from inside another `with` (the session is borrowed once).
pub fn with<R>(f: impl FnOnce(&mut FontSession) -> R) -> R {
    SESSION.with(|s| f(&mut s.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_is_shared_by_whoever_asks() {
        with(|s| s.open_glyph(65));
        assert_eq!(with(|s| s.cp), Some(65));
        with(|s| s.close_glyph());
        assert_eq!(with(|s| s.cp), None);
    }
}
