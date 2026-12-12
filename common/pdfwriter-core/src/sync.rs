//! Saving a document to the server. The server keeps the page list in its database (add / delete / rotate /
//! reorder have their own routes) and the annotations in the `.kbpdf` file (`PUT /pdf-docs/:id/pages/:n`), so a save
//! is a short script: delete the pages the user removed, add the new ones, reorder, then write every page. This
//! module only plans it (pure); the caller sends the requests (`kubuno-paintsharp-pdfwriter-common::server`).

use crate::document::Document;

/// What a save has to change in the page list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePlan {
    /// The numbers (1-based, as the server has them when the plan starts) of the pages to delete, highest first so
    /// the numbers of the others stay valid while deleting.
    pub delete_numbers: Vec<u32>,
    /// The ids of the pages the server does not know yet, in document order.
    pub new_ids: Vec<String>,
    /// The loaded ids that survive, in their server order (the order of the server after the deletions).
    pub kept: Vec<String>,
}

/// Compares the page ids the server had when the document was opened (`loaded`, in server order) with `doc`.
pub fn plan_pages(loaded: &[String], doc: &Document) -> PagePlan {
    let mut delete_numbers: Vec<u32> = loaded.iter().enumerate().filter(|(_, id)| doc.page_index(id).is_none()).map(|(i, _)| i as u32 + 1).collect();
    delete_numbers.sort_unstable_by(|a, b| b.cmp(a));
    let kept: Vec<String> = loaded.iter().filter(|id| doc.page_index(id).is_some()).cloned().collect();
    let new_ids: Vec<String> = doc.pages.iter().filter(|p| !loaded.contains(&p.id)).map(|p| p.id.clone()).collect();
    PagePlan { delete_numbers, new_ids, kept }
}

/// The `order` body of `POST /pages/reorder` that turns the server's current page order (`current`, after the
/// deletions and additions) into `desired`: for each position, the current number of the page that goes there.
/// `None` when nothing has to move (or the lists do not hold the same pages).
pub fn reorder_body(current: &[String], desired: &[String]) -> Option<Vec<u32>> {
    if current.len() != desired.len() {
        return None;
    }
    let order: Option<Vec<u32>> = desired.iter().map(|id| current.iter().position(|c| c == id).map(|i| i as u32 + 1)).collect();
    let order = order?;
    if order.iter().enumerate().all(|(i, n)| *n == i as u32 + 1) {
        None
    } else {
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Page;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn deleted_and_new_pages_are_planned() {
        let loaded = ids(&["a", "b", "c", "d"]);
        let mut doc = Document::new("T", &ids(&["c", "a", "x"]));
        let plan = plan_pages(&loaded, &doc);
        assert_eq!(plan.delete_numbers, vec![4, 2], "highest first");
        assert_eq!(plan.kept, ids(&["a", "c"]));
        assert_eq!(plan.new_ids, ids(&["x"]));
        doc.pages.push(Page::blank("y", 1.0, 1.0));
        assert_eq!(plan_pages(&loaded, &doc).new_ids, ids(&["x", "y"]));
        let untouched = Document::new("T", &loaded);
        let p = plan_pages(&loaded, &untouched);
        assert!(p.delete_numbers.is_empty() && p.new_ids.is_empty());
    }

    #[test]
    fn the_reorder_body_maps_positions_to_current_numbers() {
        // The server has [a, c, x]; the document wants [c, a, x].
        assert_eq!(reorder_body(&ids(&["a", "c", "x"]), &ids(&["c", "a", "x"])), Some(vec![2, 1, 3]));
        assert_eq!(reorder_body(&ids(&["a", "b"]), &ids(&["a", "b"])), None);
        assert_eq!(reorder_body(&ids(&["a", "b"]), &ids(&["a"])), None);
        assert_eq!(reorder_body(&ids(&["a", "b"]), &ids(&["a", "z"])), None);
    }
}
