//! A file whose cross-reference table is broken is read by looking for its objects, and the ones its
//! updates deleted or replaced are still among them. What the updates say is followed where it can
//! be read, and where it can't, the user hears that something deleted may show again.

use std::sync::Arc;

use halopdf_engine::{CombineSource, DocId, Edit, Session};

use crate::support::pdf;

/// A file as its updates leave it, written with a table or stream for each.
struct File {
    bytes: Vec<u8>,
    /// Where the last section is.
    section: usize,
}

const SIZE: u32 = 30;

impl File {
    /// One page that shows the streams `contents` names. Objects 6 and 7 show "Kept" and "Secret".
    fn new(contents: &str) -> Self {
        let text = |text: &str, y: u32| String::from_utf8(pdf::stream("", format!("BT /F1 24 Tf 20 {y} Td ({text}) Tj ET"))).unwrap();
        let mut file = Self { bytes: b"%PDF-1.7\n".to_vec(), section: 0 };
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> /Contents {contents} >>");
        let objects = [
            (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
            (2, "<< /Type /Pages /Kids [5 0 R] /Count 1 >>".to_string()),
            (3, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string()),
            (5, page),
            (6, text("Kept", 150)),
            (7, text("Secret", 50)),
        ];
        file.update(&objects, &[(0, 65535)]);
        file
    }

    fn objects(&mut self, objects: &[(u32, String)]) -> Vec<(u32, usize)> {
        let mut at = Vec::new();
        for (num, body) in objects {
            at.push((*num, self.bytes.len()));
            self.bytes.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        at
    }

    fn prev(&self) -> String {
        if self.section == 0 { String::new() } else { format!("/Prev {}", self.section) }
    }

    fn end(&mut self, section: usize) {
        self.bytes.extend_from_slice(format!("startxref\n{section}\n%%EOF\n").as_bytes());
        self.section = section;
    }

    /// Appends `objects` and a table that lists them, and calls `freed` free, each with its next generation.
    fn update(&mut self, objects: &[(u32, String)], freed: &[(u32, u32)]) {
        let written = self.objects(objects);
        let (prev, section) = (self.prev(), self.bytes.len());
        self.bytes.extend_from_slice(b"xref\n");
        for (num, generation) in freed {
            self.bytes.extend_from_slice(format!("{num} 1\n0000000000 {generation:05} f \n").as_bytes());
        }
        for (num, at) in written {
            self.bytes.extend_from_slice(format!("{num} 1\n{at:010} 00000 n \n").as_bytes());
        }
        self.bytes.extend_from_slice(format!("trailer\n<< /Size {SIZE} /Root 1 0 R {prev} >>\n").as_bytes());
        self.end(section);
    }

    /// Appends object stream `num` with `members`, and a cross-reference stream, the object after
    /// it, that lists them and calls `freed` free.
    fn packed_update(&mut self, num: u32, members: &[(u32, String)], freed: &[u32]) {
        let (mut index, mut data) = (String::new(), String::new());
        for (member, body) in members {
            index.push_str(&format!("{member} {} ", data.len()));
            data.push_str(&format!("{body} "));
        }
        let head = format!("/Type /ObjStm /N {} /First {} /Filter /FlateDecode", members.len(), index.len());
        let at = self.bytes.len();
        let packed = halopdf_filters::encode_flate(format!("{index}{data}").as_bytes());
        self.bytes.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        self.bytes.extend_from_slice(&pdf::stream(&head, packed));
        self.bytes.extend_from_slice(b"\nendobj\n");
        let section = self.bytes.len();
        let mut rows: Vec<(u32, [u8; 5])> = members.iter().enumerate().map(|(i, (member, _))| (*member, row(2, num as usize, i))).collect();
        rows.extend(freed.iter().map(|num| (*num, row(0, 0, 1))));
        rows.extend([(num, row(1, at, 0)), (num + 1, row(1, section, 0))]);
        let index: Vec<String> = rows.iter().map(|(num, _)| format!("{num} 1")).collect();
        let head = format!("/Type /XRef /Size {SIZE} /Root 1 0 R {} /W [1 3 1] /Index [{}] /Filter /FlateDecode", self.prev(), index.join(" "));
        let rows = halopdf_filters::encode_flate(&rows.iter().flat_map(|(_, row)| *row).collect::<Vec<u8>>());
        self.bytes.extend_from_slice(format!("{} 0 obj\n", num + 1).as_bytes());
        self.bytes.extend_from_slice(&pdf::stream(&head, rows));
        self.bytes.extend_from_slice(b"\nendobj\n");
        self.end(section);
    }

    /// The file with the way to its sections broken: no `startxref` leads to one.
    fn broken(&self) -> Arc<Vec<u8>> {
        let mut out = Vec::new();
        let mut rest = self.bytes.as_slice();
        while let Some(at) = rest.windows(10).position(|w| w == b"startxref\n") {
            let number = rest[at + 10..].iter().take_while(|b| b.is_ascii_digit()).count();
            out.extend_from_slice(&rest[..at + 10]);
            // As long as it was, so that an attached file keeps its length.
            out.extend(std::iter::repeat_n(b'9', number));
            rest = &rest[at + 10 + number..];
        }
        out.extend_from_slice(rest);
        Arc::new(out)
    }
}

fn row(kind: u8, second: usize, third: usize) -> [u8; 5] {
    [kind, (second >> 16) as u8, (second >> 8) as u8, second as u8, third as u8]
}

fn open(bytes: &Arc<Vec<u8>>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
    (s, id)
}

/// What the page view, the document and a file saved from it show of the page, all alike.
fn shown(bytes: &Arc<Vec<u8>>) -> String {
    let (mut s, id) = open(bytes);
    let text = pdf::text(&s.get(id).unwrap().bytes, 0);
    assert_eq!(pdf::text(&s.save_bytes(id).unwrap(), 0), text, "saved");
    assert_eq!(pdf::text(&s.save_full_bytes(id).unwrap(), 0), text, "saved as");
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    assert_eq!(pdf::text(&s.save_bytes(id).unwrap(), 0), text, "edited and saved");
    let source: CombineSource = ("a.pdf".into(), bytes.clone(), None);
    assert_eq!(pdf::text(&s.combine_ranges(&[source]).unwrap(), 0), text, "combined");
    text
}

fn told(bytes: &Arc<Vec<u8>>) -> bool {
    let (s, id) = open(bytes);
    s.get(id).unwrap().page_check().unwrap().report().deleted_may_show
}

/// Whether the table has to be rebuilt to read the file.
fn rebuilt(bytes: &Arc<Vec<u8>>) -> bool {
    halopdf_cos::Document::open(bytes.clone()).unwrap().reconstructed()
}

#[test]
fn what_an_update_deleted_stays_deleted_when_the_table_is_rebuilt() {
    let mut by_table = File::new("[6 0 R 7 0 R]");
    by_table.update(&[], &[(7, 1)]);
    let mut by_stream = File::new("[6 0 R 7 0 R]");
    by_stream.packed_update(10, &[(12, "(new)".into())], &[7]);
    let mut then_another = File::new("[6 0 R 7 0 R]");
    then_another.update(&[], &[(7, 1)]);
    then_another.update(&[(13, "(more)".into())], &[]);
    for (what, file) in [("a table", by_table), ("a stream", by_stream), ("an update before the last", then_another)] {
        assert_eq!(pdf::text(&Arc::new(file.bytes.clone()), 0), "Kept", "{what}: the file as it was");
        assert_eq!(shown(&file.broken()), "Kept", "{what}");
        assert!(rebuilt(&file.broken()) && !told(&file.broken()), "{what}: nothing is uncertain");
    }
}

/// A newer version packed in an object stream was taken for older than one that stands by itself.
#[test]
fn what_an_update_replaced_stays_replaced_when_the_table_is_rebuilt() {
    let page = |contents: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> /Contents {contents} >>")
    };
    let mut once = File::new("[6 0 R 7 0 R]");
    once.packed_update(10, &[(5, page("6 0 R"))], &[]);
    let mut twice = File::new("[6 0 R 7 0 R]");
    twice.packed_update(10, &[(5, page("7 0 R"))], &[]);
    twice.packed_update(14, &[(5, page("6 0 R"))], &[]);
    let mut taken_out = File::new("[6 0 R 7 0 R]");
    taken_out.packed_update(10, &[(5, page("7 0 R"))], &[]);
    taken_out.update(&[(5, page("6 0 R"))], &[]);
    for (what, file) in [("packed once", once), ("packed twice", twice), ("packed, then not", taken_out)] {
        assert_eq!(pdf::text(&Arc::new(file.bytes.clone()), 0), "Kept", "{what}: the file as it was");
        assert_eq!(shown(&file.broken()), "Kept", "{what}");
        assert!(rebuilt(&file.broken()) && !told(&file.broken()), "{what}");
    }
}

/// Only an update deletes. Content that the table of its own revision calls free, or whose number was
/// used again, is there to be seen.
#[test]
fn what_no_update_deleted_is_shown() {
    let mut contradictory = File::new("[6 0 R 7 0 R]");
    let entry = contradictory.bytes.windows(4).position(|w| w == b"7 1\n").unwrap() + 4;
    contradictory.bytes[entry..entry + 18].copy_from_slice(b"0000000000 00001 f");
    let mut again = File::new("[6 0 R 7 0 R]");
    again.update(&[], &[(7, 1)]);
    let text = String::from_utf8(pdf::stream("", "BT /F1 24 Tf 20 50 Td (Again) Tj ET")).unwrap();
    again.update(&[(7, text)], &[]);
    // An attached PDF that isn't compressed: neither its objects nor what its updates deleted are this file's.
    let mut attached = File::new("[6 0 R 7 0 R]");
    let mut inner = File::new("[6 0 R]");
    inner.update(&[], &[(7, 1), (6, 1)]);
    attached.update(&[(15, String::from_utf8(pdf::stream("/Type /EmbeddedFile", &inner.bytes)).unwrap())], &[]);
    for (what, file, expected) in
        [("a wrong table", contradictory, "KeptSecret"), ("a number used again", again, "KeptAgain"), ("an attached file", attached, "KeptSecret")]
    {
        assert_eq!(shown(&file.broken()).replace(['\n', ' '], ""), expected, "{what}");
        assert!(rebuilt(&file.broken()) && !told(&file.broken()), "{what}");
    }
}

/// An update whose section is gone may have deleted anything before it.
#[test]
fn the_user_hears_that_something_deleted_may_show() {
    let cut_at = |bytes: &[u8], mark: &[u8]| {
        let end = bytes.windows(mark.len()).rposition(|w| w == mark).unwrap();
        Arc::new(bytes[..end].to_vec())
    };
    let mut updated = File::new("[6 0 R 7 0 R]");
    updated.update(&[(13, "(more)".into())], &[(7, 1)]);
    // The end of the file is missing, with the section of the last update: it is read as it was
    // before that, or, when the way to the first section is broken too, rebuilt.
    let cut = cut_at(&updated.bytes, b"xref\n7 1");
    let broken = cut_at(&updated.broken(), b"xref\n7 1");
    assert_eq!((rebuilt(&cut), rebuilt(&broken)), (false, true));
    for file in [&cut, &broken] {
        assert_eq!(shown(file).replace('\n', " "), "Kept Secret");
        assert!(told(file));
        // It is told until the document closes, whatever is edited.
        let (mut s, id) = open(file);
        s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
        let report = s.get(id).unwrap().page_check().unwrap().report();
        assert!(report.deleted_may_show && !report.is_empty());
    }
    // One revision, cut the same way, never had anything deleted from it, and a whole file is sound.
    let first = File::new("[6 0 R 7 0 R]").bytes;
    let cut = cut_at(&first, b"xref\n0 1");
    assert!(rebuilt(&cut) && !told(&cut));
    assert!(!told(&Arc::new(first)) && !told(&Arc::new(updated.bytes)));
}
