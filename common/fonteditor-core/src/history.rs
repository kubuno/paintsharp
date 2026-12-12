//! The document with its undo / redo stack.
//!
//! The web editor snapshots the whole font as JSON before every edit. Here an entry only holds what the edit
//! touched - one glyph, the font metrics or the kerning list - so a 100-step history of a large font stays small.
//! An edit is made through [`FontEditor::edit`] (one undo step), or as a live gesture ([`FontEditor::begin`],
//! changes through [`FontEditor::font_mut`], then [`FontEditor::finish`]: one undo step for a whole drag).

use crate::geometry::default_advance;
use crate::model::{FontData, FontGlyph, FontKernPair};

/// The undo depth of the web editor.
const DEPTH: usize = 100;

/// The font-wide settings of the info panel.
#[derive(Debug, Clone, PartialEq)]
pub struct FontMeta {
    pub family_name: String,
    pub style_name: String,
    pub units_per_em: f64,
    pub ascender: f64,
    pub descender: f64,
    pub cap_height: f64,
    pub x_height: f64,
}

impl FontMeta {
    fn of(f: &FontData) -> Self {
        Self { family_name: f.family_name.clone(), style_name: f.style_name.clone(), units_per_em: f.units_per_em, ascender: f.ascender, descender: f.descender, cap_height: f.cap_height, x_height: f.x_height }
    }
    fn apply(self, f: &mut FontData) {
        f.family_name = self.family_name;
        f.style_name = self.style_name;
        f.units_per_em = self.units_per_em;
        f.ascender = self.ascender;
        f.descender = self.descender;
        f.cap_height = self.cap_height;
        f.x_height = self.x_height;
    }
}

/// What an edit touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One glyph (its contours and its advance), by code point.
    Glyph(u32),
    /// The metrics and names.
    Meta,
    /// The kerning pairs.
    Kerning,
}

/// The state of a [`Scope`] at some moment.
#[derive(Debug, Clone, PartialEq)]
pub enum Snapshot {
    Glyph(u32, Option<FontGlyph>),
    Meta(FontMeta),
    Kerning(Vec<FontKernPair>),
}

/// A gesture in progress: the state of its scope when it began.
#[derive(Debug, Clone, PartialEq)]
pub struct Gesture(Snapshot);

/// The font being edited, its history and its saved mark.
#[derive(Debug, Clone)]
pub struct FontEditor {
    font: FontData,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    revision: u64,
    saved: u64,
}

impl FontEditor {
    pub fn new(font: FontData) -> Self {
        Self { font, undo: Vec::new(), redo: Vec::new(), revision: 0, saved: 0 }
    }

    pub fn font(&self) -> &FontData {
        &self.font
    }

    /// The font for live gesture edits: no history entry is made, [`FontEditor::finish`] makes it.
    pub fn font_mut(&mut self) -> &mut FontData {
        &mut self.font
    }

    /// Replaces the document (a file or server load): history and saved mark are reset.
    pub fn replace(&mut self, font: FontData) {
        *self = Self::new(font);
    }

    /// A counter that changes with every edit (a control repaints when it moves).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.revision;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn capture(&self, scope: Scope) -> Snapshot {
        match scope {
            Scope::Glyph(cp) => Snapshot::Glyph(cp, self.font.glyph(cp).cloned()),
            Scope::Meta => Snapshot::Meta(FontMeta::of(&self.font)),
            Scope::Kerning => Snapshot::Kerning(self.font.kerning.clone()),
        }
    }

    /// Writes `snap` into the font and returns what it replaced.
    fn restore(&mut self, snap: Snapshot) -> Snapshot {
        match snap {
            Snapshot::Glyph(cp, g) => {
                let current = Snapshot::Glyph(cp, self.font.glyph(cp).cloned());
                match g {
                    Some(g) => {
                        self.font.glyphs.insert(cp.to_string(), g);
                    }
                    None => {
                        self.font.glyphs.remove(&cp.to_string());
                    }
                }
                current
            }
            Snapshot::Meta(m) => {
                let current = Snapshot::Meta(FontMeta::of(&self.font));
                m.apply(&mut self.font);
                current
            }
            Snapshot::Kerning(k) => {
                Snapshot::Kerning(std::mem::replace(&mut self.font.kerning, k))
            }
        }
    }

    /// Starts a gesture over `scope`.
    pub fn begin(&self, scope: Scope) -> Gesture {
        Gesture(self.capture(scope))
    }

    /// The scope of a gesture.
    fn scope_of(g: &Gesture) -> Scope {
        match &g.0 {
            Snapshot::Glyph(cp, _) => Scope::Glyph(*cp),
            Snapshot::Meta(_) => Scope::Meta,
            Snapshot::Kerning(_) => Scope::Kerning,
        }
    }

    /// Ends a gesture: one undo step when the scope changed since [`FontEditor::begin`]. Returns whether it did.
    pub fn finish(&mut self, g: Gesture) -> bool {
        if self.capture(Self::scope_of(&g)) == g.0 {
            return false;
        }
        self.undo.push(g.0);
        if self.undo.len() > DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        true
    }

    /// Makes one undo step out of `f`'s changes.
    pub fn edit<R>(&mut self, scope: Scope, f: impl FnOnce(&mut FontData) -> R) -> R {
        let g = self.begin(scope);
        let r = f(&mut self.font);
        self.finish(g);
        r
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(s) => {
                let inverse = self.restore(s);
                self.redo.push(inverse);
                self.revision += 1;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(s) => {
                let inverse = self.restore(s);
                self.undo.push(inverse);
                self.revision += 1;
                true
            }
            None => false,
        }
    }

    /// The glyph `cp`, created with the default advance when it does not exist yet (the web's `ensureGlyph`).
    pub fn ensure_glyph(font: &mut FontData, cp: u32) -> &mut FontGlyph {
        let advance = default_advance(font, cp);
        font.glyphs.entry(cp.to_string()).or_insert_with(|| FontGlyph::new(cp, advance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::rect_contour;

    fn editor() -> FontEditor {
        FontEditor::new(FontData::empty("T"))
    }

    #[test]
    fn an_edit_is_one_undoable_step_and_redo_restores_it() {
        let mut e = editor();
        assert!(!e.is_dirty());
        e.edit(Scope::Glyph(65), |f| FontEditor::ensure_glyph(f, 65).contours.push(rect_contour(0.0, 0.0, 10.0, 10.0)));
        assert!(e.is_dirty());
        assert_eq!(e.font().glyph(65).map(|g| g.contours.len()), Some(1));
        assert_eq!(e.font().glyph(65).map(|g| g.advance), Some(550.0));
        assert!(e.undo());
        assert!(e.font().glyph(65).is_none(), "undoing the creation removes the glyph");
        assert!(e.redo());
        assert_eq!(e.font().glyph(65).map(|g| g.contours.len()), Some(1));
        assert!(!e.redo());
    }

    #[test]
    fn a_gesture_makes_one_step_for_a_whole_drag_and_none_when_nothing_moved() {
        let mut e = editor();
        e.edit(Scope::Glyph(65), |f| FontEditor::ensure_glyph(f, 65).contours.push(rect_contour(0.0, 0.0, 10.0, 10.0)));
        let g = e.begin(Scope::Glyph(65));
        for dx in 1..=20 {
            if let Some(gl) = e.font_mut().glyphs.get_mut("65") {
                gl.contours[0][0].x = f64::from(dx);
            }
        }
        assert!(e.finish(g));
        let g = e.begin(Scope::Glyph(65));
        assert!(!e.finish(g), "an unchanged gesture records nothing");
        assert!(e.undo());
        assert_eq!(e.font().glyph(65).map(|g| g.contours[0][0].x), Some(0.0));
        assert!(e.undo());
        assert!(!e.can_undo());
    }

    #[test]
    fn a_new_edit_clears_redo_and_the_saved_mark_follows_undo() {
        let mut e = editor();
        e.edit(Scope::Meta, |f| f.family_name = "A".into());
        e.mark_saved();
        assert!(!e.is_dirty());
        e.undo();
        assert!(e.is_dirty());
        assert_eq!(e.font().family_name, "T");
        e.edit(Scope::Meta, |f| f.ascender = 900.0);
        assert!(!e.can_redo());
    }

    #[test]
    fn kerning_and_metrics_undo_independently_of_glyphs() {
        let mut e = editor();
        e.edit(Scope::Kerning, |f| f.kerning.push(FontKernPair::new(65, 86, -40.0)));
        e.edit(Scope::Meta, |f| f.units_per_em = 2048.0);
        e.undo();
        assert_eq!(e.font().units_per_em, 1000.0);
        assert_eq!(e.font().kerning.len(), 1);
        e.undo();
        assert!(e.font().kerning.is_empty());
    }

    #[test]
    fn the_history_is_bounded() {
        let mut e = editor();
        for i in 0..150 {
            e.edit(Scope::Meta, |f| f.ascender = 800.0 + f64::from(i));
        }
        let mut n = 0;
        while e.undo() {
            n += 1;
        }
        assert_eq!(n, DEPTH);
    }
}
