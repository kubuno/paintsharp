//! The custom-drawn controls: the page view (`page_canvas`), the thumbnails panel (`page_list`), the signature pad
//! (`signature_pad`), and the Direct2D / Canvas surface the core's painters draw on (`surface`). The status bar's zoom
//! is the framework's `<ZoomControl>`.

pub mod page_canvas;
pub mod page_list;
pub mod signature_pad;
pub mod surface;

use std::cell::RefCell;
use std::rc::Rc;

use kubuno_paintsharp_pdfwriter_core::Editor;

/// The open document, shared by the window, the page view and the thumbnails (one UI thread).
pub type Shared = Rc<RefCell<Editor>>;
