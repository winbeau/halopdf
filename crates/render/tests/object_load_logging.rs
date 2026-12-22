//! A damaged file with many bad objects keeps its readable page and says what it couldn't read
//! in one bounded warning, without a log line per object. Inspection reads objects lazily
//! through the document model's reader, which records what it couldn't read instead of logging
//! it, so a file of thousands of broken objects costs one warning line however many there are.
//! This integration binary owns its logger; the lock isolates captures between tests.

use std::sync::{Arc, Mutex, Once};

use halopdf_cos::{Algorithm, Dict, Document, NewEncryption, Object, SaveOptions, write_full};
use halopdf_render::{DocInfo, inspect};
use log::{Level, LevelFilter, Log, Metadata, Record};

static TEST_LOCK: Mutex<()> = Mutex::new(());
static RECORDS: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());
static INIT: Once = Once::new();
struct Capture;
impl Log for Capture {
    /// Capture what the readers inspection goes through log: the document model and HaloPDF's own.
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target().starts_with("craft_pdf") || metadata.target().starts_with("halopdf")
    }
    /// Record matching messages and severity for the serialized test capture.
    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push((record.level(), record.args().to_string()));
        }
    }
    /// Keep captured records until the test explicitly clears them.
    fn flush(&self) {}
}

/// Install the shared logger once and clear records under the caller's test lock.
fn start_capture() {
    INIT.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(LevelFilter::Trace);
    });
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Snapshot captured diagnostics, recovering the test mutex after poisoning.
fn records() -> Vec<(Level, String)> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The page every fixture keeps readable: it draws "Visible" in Helvetica (object 5).
fn readable_objects(annots: &str) -> Vec<Vec<u8>> {
    vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R{annots} >>")
            .into_bytes(),
        b"<< /Length 38 >>\nstream\nBT /F1 12 Tf 20 150 Td (Visible) Tj ET\nendstream".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ]
}

/// `/Annots` naming objects `first..first + count`.
fn annots(first: usize, count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    let refs: Vec<String> = (first..first + count).map(|n| format!("{n} 0 R")).collect();
    format!(" /Annots [{}]", refs.join(" "))
}

/// A readable page whose `/Annots` names `bad_objects` malformed objects and `bad_members`
/// objects in object streams that can't be read (their member offsets lie past the data).
fn fixture(bad_objects: usize, bad_members: usize) -> Vec<u8> {
    let first = 6;
    let mut objects = readable_objects(&annots(first, bad_objects + bad_members));
    objects.extend((0..bad_objects).map(|_| b"not a pdf object".to_vec()));
    // The members come after the bad objects, then one container each.
    let members: Vec<usize> = (first + bad_objects..first + bad_objects + bad_members).collect();
    let containers = first + bad_objects + bad_members;
    let compressed: Vec<(usize, usize)> = members.iter().enumerate().map(|(i, m)| (*m, containers + i)).collect();
    let mut all = objects;
    // Placeholders keep the numbering: compressed members have no body in the file.
    all.extend(members.iter().map(|_| Vec::new()));
    all.extend(members.iter().map(|m| invalid_object_stream(*m)));
    pdf_with_xref_stream(all, &compressed)
}

/// An object stream listing `member` at an offset past its one-byte content.
fn invalid_object_stream(member: usize) -> Vec<u8> {
    let index = format!("{member} 99 ");
    let content = format!("{index}x");
    format!("<< /Type /ObjStm /N 1 /First {} /Length {} >>\nstream\n{content}\nendstream", index.len(), content.len()).into_bytes()
}

/// Serialize synthetic indirect objects, numbered from 1, with a cross-reference stream; each
/// `(member, container)` of `compressed` is the first member of that object stream.
fn pdf_with_xref_stream(objects: Vec<Vec<u8>>, compressed: &[(usize, usize)]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let xref_id = objects.len() + 1;
    let mut entries = vec![(0u8, 0u32, 65535u16)];
    for (i, object) in objects.iter().enumerate() {
        let num = i + 1;
        if let Some((_, container)) = compressed.iter().find(|(m, _)| *m == num) {
            entries.push((2, u32::try_from(*container).unwrap(), 0));
            continue;
        }
        entries.push((1, u32::try_from(pdf.len()).unwrap(), 0));
        pdf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    entries.push((1, u32::try_from(xref).unwrap(), 0));
    let mut rows = Vec::new();
    for (kind, first, second) in entries {
        rows.push(kind);
        rows.extend_from_slice(&first.to_be_bytes());
        rows.extend_from_slice(&second.to_be_bytes());
    }
    pdf.extend_from_slice(
        format!("{xref_id} 0 obj\n<< /Type /XRef /Size {} /Root 1 0 R /W [1 4 2] /Length {} >>\nstream\n", xref_id + 1, rows.len()).as_bytes(),
    );
    pdf.extend_from_slice(&rows);
    pdf.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    pdf
}

/// Serialize synthetic indirect objects with a classic cross-reference table.
fn pdf_with_objects(objects: Vec<Vec<u8>>) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        pdf.extend_from_slice(object);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    pdf
}

/// A file whose `startxref` points just after `xref` (a known producer mistake), so its
/// cross-reference data is repaired, with a page naming 1,250 malformed objects.
fn repaired_fixture() -> Vec<u8> {
    let mut objects = readable_objects(&annots(6, 1250));
    objects.extend((0..1250).map(|_| b"not a pdf object".to_vec()));
    let pdf = String::from_utf8(pdf_with_objects(objects)).unwrap();
    let xref = pdf.find("xref\n").unwrap();
    let start = pdf.rfind("startxref\n").unwrap();
    format!("{}startxref\n{}\n%%EOF\n", &pdf[..start], xref + 4).into_bytes()
}

/// Inspect `pdf` (with `password`): its one page reads and its font is listed.
fn inspect_page(pdf: Vec<u8>, password: Option<&str>) -> DocInfo {
    let info = inspect(Arc::new(pdf), password).unwrap();
    assert_eq!(info.pages.len(), 1);
    assert!(info.fonts.iter().any(|f| f.name.contains("Helvetica")), "readable objects are kept: {:?}", info.fonts);
    info
}

/// The warnings about objects that could not be read.
fn unreadable_warnings(info: &DocInfo) -> Vec<&str> {
    info.warnings.iter().map(String::as_str).filter(|w| w.contains("could not be read")).collect()
}

/// One warning line counting `total` unreadable objects, and nothing logged.
fn assert_counted(info: &DocInfo, total: usize) {
    let warnings = unreadable_warnings(info);
    assert_eq!(warnings.len(), 1, "{:?}", info.warnings);
    let count = if total == 1 { "One object".to_owned() } else { format!("{total} objects") };
    assert!(warnings[0].starts_with(&count), "{warnings:?}");
    assert!(records().is_empty(), "every unreadable object is counted, not logged: {} records", records().len());
}

/// Few enough unreadable objects are each named with the reason: objects 6 and up, `count` of them.
fn assert_named(pdf: Vec<u8>, count: usize, reason: &str) {
    let doc = Document::open(Arc::new(pdf)).unwrap();
    let numbers: Vec<u32> = (6..6 + u32::try_from(count).unwrap()).collect();
    assert!(numbers.iter().all(|n| doc.try_get(*n).is_err()));
    let notes = doc.unreadable_objects();
    assert_eq!(notes.len(), count, "{notes:?}");
    for (note, n) in notes.iter().zip(numbers) {
        assert!(note.contains(&format!("{n} 0")) && note.contains("could not be read: ") && note.contains(reason), "{note}");
    }
}

/// A readable page is kept while 1,250 malformed objects are counted in one warning.
#[test]
fn malformed_objects_log_bounded_details_and_an_exact_summary() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let info = inspect_page(fixture(1250, 0), None);
    assert!(info.annotations.is_empty());
    assert_counted(&info, 1250);
}

/// Ordinary objects and objects in object streams that can't be read are counted together.
#[test]
fn ordinary_and_object_stream_failures_share_one_log_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let info = inspect_page(fixture(20, 30), None);
    assert_counted(&info, 50);
}

/// Each inspection of a repaired file counts afresh, and says it was repaired as the document
/// model does.
#[test]
fn repaired_inspection_counts_afresh_on_every_open() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let pdf = repaired_fixture();
    assert!(!Document::open(Arc::new(pdf.clone())).unwrap().repair_log().is_empty(), "the fixture needs a repair");
    for _ in 0..2 {
        start_capture();
        let info = inspect_page(pdf.clone(), None);
        assert_counted(&info, 1250);
    }
}

/// A healthy file has no warning; a few bad objects are counted exactly.
#[test]
fn healthy_and_small_damaged_files_keep_their_diagnostics() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let info = inspect_page(fixture(0, 0), None);
    assert!(info.warnings.is_empty(), "{:?}", info.warnings);
    assert!(records().is_empty());
    for count in [1, 3, 8] {
        start_capture();
        assert_counted(&inspect_page(fixture(count, 0), None), count);
        assert_named(fixture(count, 0), count, "unexpected keyword");
    }
}

/// Concurrent inspections count their own objects.
#[test]
fn concurrent_document_reads_have_independent_budgets() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let a = std::thread::spawn(|| inspect_page(fixture(50, 0), None));
    let b = std::thread::spawn(|| inspect_page(fixture(40, 0), None));
    assert_counted(&a.join().unwrap(), 50);
    assert_counted(&b.join().unwrap(), 40);
}

/// Streams whose `/Length` is missing or names no object are read by their `endstream`,
/// without a log line each.
#[test]
fn deferred_stream_length_errors_share_the_load_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for length in ["", " /Length 999999 0 R"] {
        start_capture();
        let mut objects = readable_objects(&annots(6, 1250));
        objects
            .extend((0..1250).map(|_| format!("<< /Type /Annot /Subtype /Square /Rect [0 0 10 10]{length} >>\nstream\nx\nendstream").into_bytes()));
        let pdf = pdf_with_objects(objects);
        let doc = Document::open(Arc::new(pdf.clone())).unwrap();
        for n in 6..6 + 1250 {
            let Object::Stream(s) = &*doc.try_get(n).unwrap() else { panic!("object {n} is a stream") };
            assert_eq!(&s.raw[..], b"x", "object {n}");
        }
        let info = inspect_page(pdf, None);
        assert_eq!(info.annotations.len(), 1250, "the streams are read");
        assert!(unreadable_warnings(&info).is_empty(), "{:?}", info.warnings);
        assert!(records().is_empty(), "{} records", records().len());
    }
}

/// An object stream of `count` members, numbered from 10000, at offsets past the data
/// (`outside`), all at the start (`duplicate`), or at the whitespace before its one member.
fn member_stream(count: usize, kind: &str, first: usize) -> Vec<u8> {
    let index: String = (0..count)
        .map(|i| {
            let offset = match kind {
                "outside" => 10000,
                "duplicate" => 0,
                _ => i,
            };
            format!("{} {offset} ", first + i)
        })
        .collect();
    let body = if kind == "whitespace" { " ".repeat(count) } else { "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] >>".to_owned() };
    let content = format!("{index}{body}");
    format!("<< /Type /ObjStm /N {count} /First {} /Length {} >>\nstream\n{content}\nendstream", index.len(), content.len()).into_bytes()
}

/// A readable page naming the members of two object streams of `count` members each.
fn member_fixture(count: usize, kind: &str) -> Vec<u8> {
    let first = 6;
    let mut objects = readable_objects(&annots(first, 2 * count));
    let containers = first + 2 * count;
    objects.extend((0..2 * count).map(|_| Vec::new()));
    objects.push(member_stream(count, kind, first));
    objects.push(member_stream(count, kind, first + count));
    let compressed: Vec<(usize, usize)> = (0..2 * count).map(|i| (first + i, containers + i / count)).collect();
    pdf_with_xref_stream(objects, &compressed)
}

/// Members at offsets past the data, sharing one offset, or holding only whitespace are counted
/// across every object stream, without a log line each.
#[test]
fn object_stream_member_warnings_are_bounded_across_all_streams() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for kind in ["outside", "duplicate", "whitespace"] {
        start_capture();
        let info = inspect_page(member_fixture(1000, kind), None);
        // Of the members sharing an offset, the first of each stream is read.
        let read = if kind == "duplicate" { 2 } else { 0 };
        assert_eq!(info.annotations.len(), read, "{kind}");
        assert_counted(&info, 2000 - read);
    }
}

/// A comment whose object-stream member is damaged is counted as unreadable; it does not show the
/// text of the comment stored after it, which no page lists any more.
#[test]
fn a_damaged_comment_does_not_show_the_next_ones_text() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let deleted = "<< /Type /Annot /Subtype /Text /Rect [0 0 10 10] /Contents (deleted) >>";
    let note = "<< /Type /Annot /Subtype /Text /Rect [0 0 10 10] /Contents ";
    // Nothing left of the comment, and its text left out: the next member's bytes follow.
    for (damaged, next) in [("  \n", deleted.to_owned()), (note, "(deleted) >>".to_owned()), (note, format!("{deleted} >>"))] {
        start_capture();
        let mut objects = readable_objects(&annots(6, 1));
        let index = format!("6 0 7 {} ", damaged.len());
        let content = format!("{index}{damaged}{next}");
        objects.extend([Vec::new(), Vec::new()]);
        objects.push(format!("<< /Type /ObjStm /N 2 /First {} /Length {} >>\nstream\n{content}\nendstream", index.len(), content.len()).into_bytes());
        let info = inspect_page(pdf_with_xref_stream(objects, &[(6, 8), (7, 8)]), None);
        assert!(info.annotations.is_empty(), "{:?}", info.annotations);
        assert_counted(&info, 1);
    }
}

/// Malformed objects, unreadable members and streams without a `/Length` together: one count.
#[test]
fn mixed_errors_and_warnings_share_one_budget_and_summary() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let first = 6;
    let mut objects = readable_objects(&annots(first, 1000 + 1 + 20));
    objects.extend((0..1000).map(|_| Vec::new()));
    objects.push(b"not an object".to_vec());
    objects.extend((0..20).map(|_| b"<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] >>\nstream\nx\nendstream".to_vec()));
    let container = objects.len() + 1;
    objects.push(member_stream(1000, "outside", first));
    let compressed: Vec<(usize, usize)> = (0..1000).map(|i| (first + i, container)).collect();
    let info = inspect_page(pdf_with_xref_stream(objects, &compressed), None);
    assert_eq!(info.annotations.len(), 20);
    assert_counted(&info, 1001);
}

/// Read `numbers` strictly from four threads at once: each is refused, and what the document
/// keeps to say about them is bounded.
fn assert_refused(doc: &Document, numbers: &[u32]) {
    std::thread::scope(|scope| {
        for part in numbers.chunks(numbers.len().div_ceil(4)) {
            scope.spawn(move || {
                for n in part {
                    let read = doc.try_get(*n);
                    assert!(read.is_err(), "object {n} read as {read:?}");
                }
            });
        }
    });
    let notes = doc.unreadable_objects();
    assert_eq!(notes.len(), 101, "a hundred objects and one line for the rest");
    assert!(notes[..100].iter().all(|n| n.contains("could not be read: ")), "{notes:?}");
    assert_eq!(notes[100], "more objects could not be read; only the first 100 are listed");
    assert!(records().is_empty(), "{} records", records().len());
}

/// The document model's strict read refuses a malformed object, and a member of an object stream
/// that can't be read, instead of giving a null that an edit would then save.
#[test]
fn strict_loading_still_refuses_malformed_objects() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for (objects, members) in [(1250, 0), (0, 1250)] {
        start_capture();
        let doc = Document::open(Arc::new(fixture(objects, members))).unwrap();
        assert!(doc.unreadable_objects().is_empty(), "nothing was read yet");
        assert_refused(&doc, &(6..6 + 1250).collect::<Vec<u32>>());
        assert_eq!(*doc.get(halopdf_cos::ObjRef::new(6, 0)), Object::Null);
        assert!(matches!(*doc.try_get(5).unwrap(), Object::Dict(_)), "the page's font still reads");
    }
}

/// An object stream read straight from the document model, with a wrong `/N` and every member at
/// an offset past its data: none reads, and what is kept to say so is bounded.
#[test]
fn direct_object_stream_parsing_also_has_a_bounded_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let first = 6;
    let mut objects = readable_objects("");
    objects.extend((0..1000).map(|_| Vec::new()));
    // Of the same width, so nothing moves: the last member is not in the index `/N` gives.
    let stream = String::from_utf8(member_stream(1000, "outside", first)).unwrap().replace("/N 1000 ", "/N 999  ");
    assert!(stream.contains("/N 999  "));
    objects.push(stream.into_bytes());
    let compressed: Vec<(usize, usize)> = (0..1000).map(|i| (first + i, first + 1000)).collect();
    let doc = Document::open(Arc::new(pdf_with_xref_stream(objects, &compressed))).unwrap();
    assert_refused(&doc, &(6..1006).collect::<Vec<u32>>());
}

/// Objects that can't be read are not read as something else: nothing of theirs is listed.
#[test]
fn strict_error_still_reports_the_suppressed_diagnostics() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    assert_refused(&Document::open(Arc::new(fixture(1250, 1250))).unwrap(), &(6..6 + 2500).collect::<Vec<u32>>());
    let info = inspect_page(fixture(1250, 1250), None);
    assert!(info.annotations.is_empty() && info.links.is_empty() && info.fields.is_empty());
    assert_counted(&info, 2500);
}

/// Small counts are exact, and the first of the members listed at one offset still reads.
#[test]
fn small_stream_diagnostics_keep_their_text_level_and_objects() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for count in [1, 8] {
        start_capture();
        assert_counted(&inspect_page(member_fixture(count, "outside"), None), 2 * count);
        assert_named(member_fixture(count, "outside"), 2 * count, "is missing");
    }
    start_capture();
    let info = inspect_page(member_fixture(1000, "duplicate"), None);
    assert_eq!(info.annotations.len(), 2, "the first valid member survives duplicate offsets");
    assert_counted(&info, 1998);
}

/// A valid compressed Length/Info pair in a stream whose `/N` is deliberately wrong; each of
/// `count` content streams has its `/Length` there.
fn compressed_lengths_fixture(count: usize) -> Vec<u8> {
    let info = "<< /Title (Captured) >>";
    let index = format!("5 0 6 {} ", info.len() + 1);
    let members = format!("{index}{info} 3");
    let contents: Vec<String> = (0..count).map(|i| format!("{} 0 R", 7 + i)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << >> /Contents [{}] >>", contents.join(" ")).into_bytes(),
        format!("<< /Type /ObjStm /N 3 /First {} /Length {} >>\nstream\n{members}\nendstream", index.len(), members.len()).into_bytes(),
        Vec::new(),
        Vec::new(),
    ];
    objects.extend((0..count).map(|_| b"<< /Length 6 0 R >>\nstream\nq Q\nendstream".to_vec()));
    let pdf = pdf_with_xref_stream(objects, &[(5, 4), (6, 4)]);
    // After every offset, so none moves.
    let root = pdf.windows(11).rposition(|w| w == b"/Root 1 0 R").unwrap();
    [&pdf[..root], b"/Info 5 0 R ", &pdf[root..]].concat()
}

/// Indirect compressed `/Length`s are read, and the Info dictionary beside them, quietly.
#[test]
fn compressed_lengths_share_the_eager_load_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for count in [1, 32] {
        start_capture();
        let pdf = compressed_lengths_fixture(count);
        let doc = Document::open(Arc::new(pdf.clone())).unwrap();
        for i in 0..count {
            let content = doc.try_get(u32::try_from(7 + i).unwrap()).unwrap();
            let Object::Stream(content) = &*content else { panic!("content {i} is a stream") };
            assert_eq!(&content.raw[..], b"q Q");
        }
        assert!(matches!(&*doc.try_get(5).unwrap(), Object::Dict(d) if d.contains(b"Title")));
        assert!(doc.unreadable_objects().is_empty(), "{:?}", doc.unreadable_objects());
        let info = inspect(Arc::new(pdf), None).unwrap();
        assert_eq!(info.pages.len(), 1);
        assert_eq!(info.title.as_deref(), Some("Captured"));
        assert!(info.warnings.is_empty(), "{:?}", info.warnings);
        assert!(records().is_empty(), "{:?}", records());
    }
}

/// The page of [`fixture`] with `count` annotations, saved encrypted (AES-128, user password
/// `user`) with every object it can in object streams; with `broken`, the object
/// stream lists fewer members than the cross-reference data places in it, leaving out the annotations.
fn encrypted_fixture(count: usize, broken: bool) -> Vec<u8> {
    let mut doc = Document::open(Arc::new(fixture(0, 0))).unwrap();
    let page = halopdf_cos::ObjRef::new(3, 0);
    let annots: Vec<Object> = (0..count)
        .map(|i| {
            let mut annot = Dict::new();
            annot.set("Type", Object::name("Annot"));
            annot.set("Subtype", Object::name("Text"));
            annot.set("Rect", vec![Object::Int(0), Object::Int(0), Object::Int(10), Object::Int(10)]);
            annot.set("Contents", Object::String(halopdf_cos::PdfString::literal(format!("note {i}"))));
            Object::Ref(doc.add(annot))
        })
        .collect();
    let Object::Dict(mut page_dict) = (*doc.get(page)).clone() else { panic!("the page is a dictionary") };
    page_dict.set("Annots", annots);
    doc.set(page, page_dict);
    doc.set_encryption(&NewEncryption {
        algorithm: Algorithm::Aes128,
        user_password: "user",
        owner_password: "owner",
        permissions: -4,
        encrypt_metadata: true,
        seed: [7; 32],
    })
    .unwrap();
    let mut pdf = write_full(&doc, &SaveOptions { object_streams: true, ..Default::default() }).unwrap();
    if broken {
        // Dictionaries are not encrypted: write a smaller /N of the same width, so no offset moves.
        // The writer puts the annotations, added last, after the page's own objects.
        let at = pdf.windows(3).position(|w| w == b"/N ").unwrap() + 3;
        let digits = pdf[at..].iter().take_while(|b| b.is_ascii_digit()).count();
        let members: usize = std::str::from_utf8(&pdf[at..at + digits]).unwrap().parse().unwrap();
        pdf[at..at + digits].copy_from_slice(format!("{:0digits$}", members - count).as_bytes());
    }
    pdf
}

/// Annotations in encrypted object streams are decrypted and read.
#[test]
fn encrypted_object_streams_share_the_load_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for count in [1, 32] {
        start_capture();
        let pdf = encrypted_fixture(count, false);
        let info = inspect_page(pdf, Some("user"));
        assert!(info.encrypted);
        assert_eq!(info.annotations.len(), count);
        assert!(info.annotations.iter().enumerate().all(|(i, a)| a.contents.as_deref() == Some(format!("note {i}").as_str())));
        assert!(unreadable_warnings(&info).is_empty(), "{:?}", info.warnings);
        assert!(records().is_empty());
    }
}

/// Encrypted object streams that can't be read are counted, with the page still read.
#[test]
fn encrypted_container_errors_are_counted_and_bounded() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for count in [1, 32] {
        let pdf = encrypted_fixture(count, true);
        start_capture();
        let info = inspect_page(pdf, Some("user"));
        assert!(info.annotations.is_empty());
        assert_counted(&info, count);
    }
}

/// Chains of indirect `/Length`s, cyclic or deeper than the reader follows, with `count`
/// streams whose `/Length` starts the chain; the Info dictionary is a link of it.
fn lookup_warning_fixture(count: usize, cycle: bool) -> Vec<u8> {
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R >>".to_vec(),
        b"<< /Length 3 >>\nstream\nq Q\nendstream".to_vec(),
        b"42".to_vec(),
    ];
    let chain = if cycle { 1 } else { 18 };
    for i in 0..chain {
        let length = if cycle {
            "6 0 R".to_string()
        } else if i + 1 == chain {
            "1".to_string()
        } else {
            format!("{} 0 R", 7 + i)
        };
        objects.push(format!("<< /Length {length} >>\nstream\nx\nendstream").into_bytes());
    }
    objects.extend((0..count).map(|_| b"<< /Length 6 0 R >>\nstream\nx\nendstream".to_vec()));
    String::from_utf8(pdf_with_objects(objects)).unwrap().replace("/Root 1 0 R", "/Root 1 0 R /Info 6 0 R").into_bytes()
}

/// Cyclic and too-deep `/Length` chains are cut, read quietly, and the page still reads.
#[test]
fn lookup_warnings_share_the_load_budget() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for cycle in [false, true] {
        for count in [0, 1, 32] {
            start_capture();
            let pdf = Arc::new(lookup_warning_fixture(count, cycle));
            assert_eq!(*Document::open(pdf.clone()).unwrap().try_get(5).unwrap(), Object::Int(42));
            let info = inspect(pdf, None).unwrap();
            assert_eq!(info.pages.len(), 1);
            // The Info dictionary is a stream, so it has no title.
            assert_eq!(info.title, None);
            assert!(records().is_empty(), "cycle={cycle}, count={count}: {:?}", records());
        }
    }
}

/// The title and page count alone, as the document model reads them from the trailer.
fn metadata(pdf: Vec<u8>) -> (Document, Option<String>, Option<i64>) {
    let doc = Document::open(Arc::new(pdf)).unwrap();
    let info = doc.trailer().get(b"Info").map(|o| doc.resolve(o)).unwrap();
    let title = info.as_dict().and_then(|d| d.get(b"Title")).and_then(|t| t.as_string().map(|t| t.to_text()));
    let catalog = doc.get(doc.root().unwrap());
    let pages = catalog.as_dict().and_then(|c| c.get(b"Pages")).map(|o| doc.resolve(o)).unwrap();
    let count = pages.as_dict().and_then(|p| p.int(b"Count"));
    (doc, title, count)
}

/// Metadata in an object stream with a wrong `/N` reads without a diagnostic of its own.
#[test]
fn compressed_lengths_metadata_does_not_start_diagnostic_batches() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    start_capture();
    let (doc, title, count) = metadata(compressed_lengths_fixture(1));
    assert_eq!(title.as_deref(), Some("Captured"));
    assert_eq!(count, Some(1));
    assert!(doc.unreadable_objects().is_empty(), "{:?}", doc.unreadable_objects());
    assert!(records().is_empty(), "{:?}", records());
}

/// Metadata behind a cyclic or too deep chain of `/Length`s: the page count reads, the cut chain
/// is no unreadable object, and nothing is logged.
#[test]
fn metadata_lookup_warnings_stay_silent() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for cycle in [false, true] {
        start_capture();
        let (doc, title, count) = metadata(lookup_warning_fixture(0, cycle));
        assert_eq!((title, count), (None, Some(1)), "the Info entry is a stream");
        assert!(doc.unreadable_objects().is_empty(), "cycle={cycle}: {:?}", doc.unreadable_objects());
        assert!(records().is_empty(), "cycle={cycle}: {:?}", records());
    }
}
