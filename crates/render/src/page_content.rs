//! What the page view reads as the content of each page, to hold against another reading of the same
//! file. The two readers put up with different damage, and where only this one gives up, the page is
//! blank on screen while everything else finds text on it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use craft_pdf::syntax::Pdf;

/// The pages of a file as the page view reads them ([`RenderPool::contents`]). To be used on another
/// thread than the interface's: the first question waits for the file to be opened.
///
/// [`RenderPool::contents`]: crate::RenderPool::contents
pub struct PageContents {
    open: Box<dyn Fn() -> Option<Arc<Pdf>> + Send + Sync>,
    pdf: OnceLock<Option<Arc<Pdf>>>,
}

impl PageContents {
    pub(crate) fn new(open: impl Fn() -> Option<Arc<Pdf>> + Send + Sync + 'static) -> Self {
        Self { open: Box::new(open), pdf: OnceLock::new() }
    }

    fn pdf(&self) -> Option<&Pdf> {
        self.pdf.get_or_init(|| (self.open)()).as_deref()
    }

    /// How many pages the page view finds; 0 when it can't open the file or its reader crashes.
    pub fn pages(&self) -> usize {
        catch_unwind(AssertUnwindSafe(|| self.pdf().map_or(0, |pdf| pdf.pages().len()))).unwrap_or(0)
    }

    /// How much content the page view reads for page `page` (0-based), in the measure of
    /// [`content_weight`]. A piece is read at a time and nothing is kept. `None` without such a
    /// page, or when the reader crashes.
    pub fn weight(&self, page: usize) -> Option<usize> {
        catch_unwind(AssertUnwindSafe(|| {
            let mut reader = self.pdf()?.pages().get(page)?.content_reader();
            let (mut piece, mut weight) = (Vec::new(), 0usize);
            while reader.read_into(&mut piece, 1 << 16) > 0 {
                weight = weight.saturating_add(content_weight(&piece));
                piece.clear();
            }
            Some(weight)
        }))
        .ok()
        .flatten()
    }
}

/// How much there is of the content `data`: its bytes that are no white space (ISO 32000-2 Table 1),
/// which is what readers join the streams of a page with, each its own way.
pub fn content_weight(data: &[u8]) -> usize {
    data.iter().filter(|b| !matches!(b, 0 | b'\t' | b'\n' | 0x0C | b'\r' | b' ')).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One page whose `/Contents` is `contents`, with `own` as the objects from 4 on.
    fn file(contents: &str, own: &[String]) -> Arc<Vec<u8>> {
        let mut bodies = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents {contents} >>"),
        ];
        bodies.extend_from_slice(own);
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1);
        for (i, body) in bodies.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", out.len()));
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let at = out.len();
        out.extend_from_slice(format!("{table}trailer << /Size {} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n", bodies.len() + 1).as_bytes());
        Arc::new(out)
    }

    fn page(contents: &str, own: &[String]) -> PageContents {
        let bytes = file(contents, own);
        PageContents::new(move || crate::backend::open(bytes.clone(), None).ok().map(Arc::new))
    }

    fn stream(entries: &str, data: &str) -> String {
        format!("<< /Length {} {entries} >>\nstream\n{data}\nendstream", data.len())
    }

    #[test]
    fn what_the_page_view_reads_is_weighed() {
        let sound = page("[4 0 R 5 0 R]", &[stream("", "0 0 10 10 re"), stream("", "f")]);
        assert_eq!(sound.pages(), 1);
        assert_eq!(sound.weight(0), Some(content_weight(b"0 0 10 10 re\n\tf\n")));
        assert_eq!(sound.weight(1), None, "no such page");
        // A dictionary with a stray word in it that this reader gives up on.
        let bad = || stream("foo", "0 0 10 10 re");
        assert_eq!(page("[4 0 R 5 0 R]", &[stream("", "q Q"), bad()]).weight(0), Some(2), "the second stream is lost");
        assert_eq!(page("[4 0 R 5 0 R]", &[bad(), stream("", "q Q")]).weight(0), Some(0), "and with the first all that follow");
        assert_eq!(page("4 0 R", &[stream("foo", "0 0 10 10 re f")]).weight(0), Some(0));
    }

    /// The page check and the page view share one opened file, whichever comes first, and the check
    /// still has its own when an edit has replaced the view.
    #[test]
    fn the_file_is_opened_once_for_the_view_and_the_check() {
        let bytes = file("4 0 R", &[stream("", "0 0 10 10 re f")]);
        let pool = crate::RenderPool::new(bytes.clone(), 2, crate::RenderConfig::default());
        let contents = pool.contents();
        assert_eq!(contents.pages(), 1);
        assert_eq!(contents.weight(0), Some(9));
        pool.set_queue(vec![crate::RenderRequest { page: 0, scale: 1.0, ..Default::default() }]);
        let start = std::time::Instant::now();
        while pool.try_recv().is_none() {
            assert!(start.elapsed().as_secs() < 30, "the page is drawn");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.contents().pages(), 1);
        assert_eq!(pool.stats().parser_builds, 1);
        let late = pool.contents();
        drop(pool);
        assert_eq!(late.pages(), 1);
        assert_eq!(crate::RenderPool::new_inline(bytes, crate::RenderConfig::default()).contents().pages(), 1);
    }
}
