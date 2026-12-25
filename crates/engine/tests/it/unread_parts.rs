//! Pictures, masks, patterns and appearances that can't be read, wherever a page or a comment draws
//! with them: nothing on the page shows that something is missing, and a file written anew would be
//! without it. Each is told once, with the pages it is on, and written off only after a yes.

use std::sync::Arc;

use halopdf_engine::{DamageReport, DocId, Edit, EditError, FieldConflicts, PartKind, Protection, Session, SplitBy, UnreadPart, print};

use crate::support::pdf;

const TEXT: &str = "BT /F1 24 Tf 20 150 Td (Shown) Tj ET";
/// A stream whose dictionary breaks off: nothing can be read of it.
const BAD: &str = "<< /Length 3 /Kind (cut >>\nstream\nq Q\nendstream";
const PASSWORD: &str = "openme";

/// Pages drawn by `pages`, each its resources, its content and its other entries, and the objects
/// `own` from 10 on.
fn file(pages: &[(&str, &str, &str)], own: &[&str]) -> Arc<Vec<u8>> {
    let first = 10 + own.len();
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", first + 2 * i)).collect();
    let mut bodies = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 200 300] >>", kids.join(" "), pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    bodies.resize(9, b"null".to_vec());
    bodies.extend(own.iter().map(|body| body.as_bytes().to_vec()));
    for (i, (resources, content, more)) in pages.iter().enumerate() {
        let content_at = first + 2 * i + 1;
        bodies.push(format!("<< /Type /Page /Parent 2 0 R /Resources {resources} /Contents {content_at} 0 R {more} >>").into_bytes());
        bodies.push(pdf::stream("", format!("{TEXT}\n{content}")));
    }
    Arc::new(pdf::build(&bodies, ""))
}

fn form(entries: &str, content: &str) -> String {
    let head = format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] {entries}");
    String::from_utf8(pdf::stream(&head, content)).unwrap()
}

fn picture(entries: &str) -> String {
    let head = format!("/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 {entries}");
    String::from_utf8(pdf::stream(&head, "x")).unwrap()
}

fn open(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), password).unwrap();
    (s, id)
}

fn report(s: &Session, id: DocId) -> DamageReport {
    s.get(id).unwrap().page_check().unwrap().report()
}

fn parts_in(bytes: &Arc<Vec<u8>>) -> Vec<UnreadPart> {
    let (s, id) = open(bytes, None);
    report(&s, id).parts
}

fn part(kind: PartKind, pages: &[usize]) -> UnreadPart {
    UnreadPart { kind, pages: pages.to_vec() }
}

const FONT: &str = "/Font << /F1 3 0 R >>";

/// One page that draws with something it reaches only through something else, and what that is.
fn cases() -> Vec<(&'static str, Arc<Vec<u8>>, PartKind)> {
    use PartKind::{Appearance, Fill, Mask, Picture, Resources};
    let one = |list: &str, content: &str, own: &[&str]| file(&[(&format!("<< {FONT} {list} >>"), content, "")], own);
    let noted = |look: &str, own: &[&str]| {
        let note = format!("/Annots [<< /Type /Annot /Subtype /Stamp /Rect [10 10 90 90] /AP {look} >>]");
        file(&[(&format!("<< {FONT} >>"), "", &note)], own)
    };
    let drawing = "/XObject << /X1 10 0 R >>";
    let holds_picture = form("/Resources << /XObject << /Im 11 0 R >> >>", "/Im Do");
    let shading = "<< /PatternType 2 /Shading 11 0 R >>";
    let gradient = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 1 1] /Function 11 0 R >>";
    let tile = String::from_utf8(pdf::stream(
        "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 9 9] /XStep 9 /YStep 9 /Resources << /XObject << /Im 11 0 R >> >>",
        "/Im Do",
    ))
    .unwrap();
    vec![
        ("a picture in a drawing", one(drawing, "/X1 Do", &[&holds_picture, BAD]), Picture),
        (
            "a picture two drawings deep",
            one(drawing, "/X1 Do", &[&form("/Resources << /XObject << /Im 12 0 R >> >>", "/Im Do"), BAD, &holds_picture]),
            Picture,
        ),
        ("the mask of a picture", one(drawing, "/X1 Do", &[&picture("/SMask 11 0 R"), BAD]), Mask),
        ("the stencil of a picture", one(drawing, "/X1 Do", &[&picture("/Mask 11 0 R"), BAD]), Mask),
        ("transparency settings", one("/ExtGState << /G 10 0 R >>", "/G gs", &["<< /Type /ExtGState /SMask << /S /Alpha"]), Mask),
        (
            "the mask of transparency settings",
            one("/ExtGState << /G 10 0 R >>", "/G gs", &["<< /Type /ExtGState /SMask << /S /Alpha /G 11 0 R >> >>", BAD]),
            Mask,
        ),
        ("a pattern", one("/Pattern << /P 10 0 R >>", "/Pattern cs /P scn 0 0 9 9 re f", &[BAD]), Fill),
        ("the gradient of a pattern", one("/Pattern << /P 10 0 R >>", "/Pattern cs /P scn 0 0 9 9 re f", &[shading, BAD]), Fill),
        ("the picture of a pattern", one("/Pattern << /P 10 0 R >>", "/Pattern cs /P scn 0 0 9 9 re f", &[&tile, BAD]), Picture),
        ("a gradient", one("/Shading << /S 10 0 R >>", "/S sh", &[BAD]), Fill),
        ("the colours of a gradient", one("/Shading << /S 10 0 R >>", "/S sh", &[gradient, BAD]), Fill),
        ("what a drawing draws with", one(drawing, "/X1 Do", &[&form("/Resources 11 0 R", "/Im Do"), "<< /XObject << /Im 3 0 R >>"]), Resources),
        ("the look of a comment", noted("<< /N 10 0 R >>", &[BAD]), Appearance),
        ("one state of a check box", noted("<< /N << /Off 11 0 R /Yes 10 0 R >> >>", &[BAD, &form("", "")]), Appearance),
        ("the list of looks", noted("10 0 R", &["<< /N 11 0 R"]), Appearance),
        ("the picture of a stamp", noted("<< /N 10 0 R >>", &[&holds_picture, BAD]), Appearance),
    ]
}

fn written_anew(s: &Session, id: DocId) -> Result<Arc<Vec<u8>>, EditError> {
    s.save_full_bytes(id)
}

/// The refusal, as text; it has to be the one the interface asks about.
fn asked<T: std::fmt::Debug>(written: Result<T, EditError>) -> String {
    match written {
        Err(e @ EditError::MissingPages(_)) => e.to_string(),
        other => panic!("not asked: {other:?}"),
    }
}

#[test]
fn a_part_reached_through_others_is_told_and_not_written_off_unasked() {
    for (what, bytes, kind) in cases() {
        let (mut s, id) = open(&bytes, None);
        let expected = DamageReport { parts: vec![part(kind, &[0])], ..DamageReport::default() };
        assert_eq!(report(&s, id), expected, "{what}");
        assert_eq!(s.get(id).unwrap().page_check().unwrap().run().len(), 1, "{what}: the page is shown without it");
        s.apply(id, Edit::SetInfo { key: "Title".into(), value: "T".into() }).unwrap();
        let saved = s.save_bytes(id).unwrap();
        assert!(saved.starts_with(&bytes), "{what}: an ordinary save appends");
        assert_eq!(parts_in(&saved), expected.parts, "{what}: and keeps it");
        let why = asked(written_anew(&s, id));
        assert!(why.starts_with("Page 1 has content that can't be read. Not shown: "), "{what}: {why}");
        assert!(why.ends_with("An ordinary save over the original file still works and keeps it."), "{what}: {why}");
        asked(s.extract(id, &[0]));
        asked(s.reduced_bytes(id));
        s.accept_missing_pages(id);
        let written = written_anew(&s, id).unwrap();
        let (again, copy) = open(&written, None);
        assert_eq!(report(&again, copy), DamageReport::default(), "{what}: after a yes");
        assert_eq!(pdf::text(&written, 0), "Shown", "{what}");
    }
}

/// What the parts are made of can be read: nothing is told, nothing refused.
#[test]
fn sound_parts_are_written_without_a_question() {
    let own = [&form("/Resources << /XObject << /Im 11 0 R /Gone 99 0 R >> >>", "/Im Do"), &picture("/SMask 12 0 R /Mask [0 1]"), &picture("")];
    let note = "/Annots [<< /Type /Annot /Subtype /Stamp /Rect [10 10 90 90] /AP << /N 10 0 R /D 98 0 R >> >> 97 0 R]";
    let bytes = file(&[(&format!("<< {FONT} /XObject << /X1 10 0 R >> /Shading 96 0 R >>"), "/X1 Do", note)], &own.map(String::as_str));
    let (s, id) = open(&bytes, None);
    assert_eq!(report(&s, id), DamageReport::default());
    written_anew(&s, id).unwrap();
}

/// A drawing that draws itself, and two that draw each other, end the search like any other.
#[test]
fn drawings_that_draw_each_other_are_looked_through_once() {
    let own = [
        form("/Resources << /XObject << /A 10 0 R /B 11 0 R >> >>", "/B Do"),
        form("/Resources << /XObject << /A 10 0 R /Im 12 0 R >> >>", "/A Do /Im Do"),
        BAD.to_string(),
    ];
    let bytes = file(&[(&format!("<< {FONT} /XObject << /X1 10 0 R >> >>"), "/X1 Do", "")], &own.each_ref().map(|body| body.as_str()));
    assert_eq!(parts_in(&bytes), [part(PartKind::Picture, &[0])]);
}

/// Forty pages with the same resources, as many programs write them, and one bad picture in them
/// that two of the pages draw.
fn shared(own: &[&str], drawn: &[usize]) -> Arc<Vec<u8>> {
    let pages: Vec<_> = (0..40).map(|i| ("10 0 R", if drawn.contains(&i) { "/Im Do" } else { "" }, "")).collect();
    file(&pages, &[&[&format!("<< {FONT} /XObject << /Im 11 0 R >> >>")[..]], own].concat())
}

#[test]
fn a_picture_many_pages_share_is_one_picture_on_the_pages_that_draw_it() {
    let (s, id) = open(&shared(&[BAD], &[3, 17]), None);
    assert_eq!(report(&s, id), DamageReport { parts: vec![part(PartKind::Picture, &[3, 17])], ..DamageReport::default() });
    let why = asked(written_anew(&s, id));
    assert!(
        why.starts_with("Some content can't be read and isn't shown: a picture on pages 4, 18. A newly written file would not have it."),
        "{why}"
    );
    // The other pages can be taken without a word.
    let file = s.extract(id, &[0, 1, 2]).unwrap();
    assert_eq!(pdf::text(&file, 2), "Shown");
    asked(s.extract(id, &[2, 3]));
    asked(s.split(id, &SplitBy::PageCount(20)));
    // On every page: still one picture, and still a way to save the rest.
    let all: Vec<usize> = (0..40).collect();
    let (mut s, id) = open(&shared(&[BAD], &all), None);
    assert_eq!(report(&s, id).parts, [part(PartKind::Picture, &all)]);
    let why = asked(written_anew(&s, id));
    assert!(why.contains("a picture on pages 1, 2, 3, 4, 5 and 35 more."), "{why}");
    s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    let why = asked(s.save_bytes(id));
    assert!(why.ends_with("A newly written file would not have it."), "every save rewrites the file now: {why}");
    s.accept_missing_pages(id);
    assert_eq!(parts_in(&s.save_bytes(id).unwrap()), []);
}

fn holds(file: &[u8], name: &str) -> bool {
    use halopdf_filters::{Filter, Params, decode_tolerant};
    let within = |data: &[u8]| data.windows(name.len()).any(|w| w == name.as_bytes());
    let starts = file.windows(7).enumerate().filter(|(at, w)| *w == b"stream\n" && !file[..*at].ends_with(b"end")).map(|(at, _)| at + 7);
    let mut unpacked = starts.filter_map(|at| decode_tolerant(&[(Filter::Flate, Params::default())], &file[at..], 1 << 24).ok());
    within(file) || unpacked.any(|(data, _)| within(&data))
}

/// A crash must not turn "can't be read" into "was never there": the copy kept for recovery is
/// written anew for some documents, and says what it lacks through edits and a second crash. The
/// marks that say so stay out of the user's files.
#[test]
fn a_recovered_copy_still_says_which_parts_are_missing() {
    let marks = |file: &Arc<Vec<u8>>| holds(file, "HaloPDFPart");
    let protect = || Edit::Protect(Protection { permissions_password: Some(PASSWORD.into()), ..Protection::default() });
    for (what, bytes, kind) in cases() {
        // Without cross-reference data there is nothing to append to.
        let (mut s, id) = open(&pdf::without_table(&bytes), None);
        s.apply(id, Edit::DuplicatePages { pages: vec![0], at: None }).unwrap();
        s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
        let mut copy = s.recovery_snapshot(id).unwrap().bytes;
        for crash in ["first", "second"] {
            let (mut s, id) = open(&copy, None);
            s.mark_recovered(id, Some("/docs/a.pdf".into()));
            assert_eq!(report(&s, id).parts, [part(kind, &[0])], "{what}: the {crash} crash");
            for written in [s.save_bytes(id), written_anew(&s, id), s.extract(id, &[0])] {
                let why = asked(written);
                assert!(why.ends_with("A newly written file would not have it."), "{what}: {why}");
            }
            s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
            copy = s.recovery_snapshot(id).unwrap().bytes;
            assert!(marks(&copy), "{what}: the copy itself says it");
        }
        let (mut s, id) = open(&copy, None);
        s.mark_recovered(id, Some("/docs/a.pdf".into()));
        let printed = s.print_pdf(id, &print::Settings { pages: vec![0], ..Default::default() }).unwrap();
        s.accept_missing_pages(id);
        let mut files = vec![
            ("save", s.save_bytes(id).unwrap()),
            ("save as", written_anew(&s, id).unwrap()),
            ("optimize", s.reduced_bytes(id).unwrap().0),
            ("extract", s.extract(id, &[0]).unwrap()),
            ("split", s.split(id, &SplitBy::PageCount(1)).unwrap()[0].2.clone()),
            ("print", Arc::new(printed)),
        ];
        let working = s.get(id).unwrap().bytes.clone();
        s.accept_missing_pages_in(&working);
        files.push(("combine", s.combine(&[("a.pdf".into(), working.clone())]).unwrap()));
        files.push(("combine each", s.combine_each([Ok::<_, EditError>(("a.pdf".to_string(), working.clone(), None))]).unwrap().unwrap()));
        files.push(("combine runs", s.combine_grouped(&[("a.pdf".into(), working.clone(), None)], &[1], &[]).unwrap()));
        for edit in brought_in(&working) {
            let (mut into, dest) = open(&Arc::new(pdf::pages(1, "")), None);
            into.accept_missing_pages_in(&working);
            into.apply(dest, edit).unwrap();
            files.push(("another document", into.save_bytes(dest).unwrap()));
        }
        s.apply(id, protect()).unwrap();
        files.push(("a password", s.save_bytes(id).unwrap()));
        for (way, file) in &files {
            assert!(!marks(file), "{what}: {way}: the mark stays out of the user's file");
            assert_eq!(parts_in(file), [], "{what}: {way}");
        }
    }
}

fn brought_in(bytes: &Arc<Vec<u8>>) -> [Edit; 2] {
    let (name, bytes) = ("b.pdf".to_string(), bytes.clone());
    [
        Edit::InsertPagesFrom { name: name.clone(), bytes: bytes.clone(), pages: Some(vec![0]), at: 0, field_conflicts: FieldConflicts::Rename },
        Edit::ReplacePages { pages: vec![0], name, bytes, src_pages: vec![0] },
    ]
}

/// Pages taken from another file go by the same question.
#[test]
fn pages_from_another_file_ask_about_their_parts() {
    for (what, bytes, kind) in cases() {
        for edit in brought_in(&bytes) {
            let (mut s, id) = open(&Arc::new(pdf::pages(1, "")), None);
            let why = asked(s.apply(id, edit.clone()).map(|_| ()));
            assert_eq!(why, "couldn't use b.pdf: Page 1 has content that can't be read. Leave that page out.", "{what}");
            s.accept_missing_pages_in(&bytes);
            s.apply(id, edit).unwrap();
            assert_eq!(parts_in(&s.save_bytes(id).unwrap()), [], "{what}: {kind:?}");
        }
    }
}

/// Comments that can't be read at all are lost with a new file just the same.
#[test]
fn comments_that_cannot_be_read_are_asked_about() {
    let page = |annots: &'static str| ("<< >>", "", annots);
    let note = "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Contents (Note)";
    let bytes = file(&[page("/Annots [10 0 R 11 0 R]"), page("/Annots 12 0 R"), page("")], &[note, note, "[10 0 R"]);
    let (mut s, id) = open(&bytes, None);
    let told = report(&s, id).annotations;
    assert_eq!(told.iter().map(|lost| (lost.page, lost.count)).collect::<Vec<_>>(), [(0, Some(2)), (1, None)]);
    let why = asked(written_anew(&s, id));
    assert!(why.contains("isn't shown: 2 comments, links or form fields on page 1, comments, links or form fields on page 2."), "{why}");
    assert!(s.extract(id, &[2]).is_ok());
    s.apply(id, Edit::DeletePages { pages: vec![2] }).unwrap();
    let copy = s.recovery_snapshot(id).unwrap().bytes;
    let (mut s, id) = open(&copy, None);
    assert_eq!(report(&s, id).annotations, told, "the copy kept for a crash says it too");
    asked(s.save_bytes(id));
    s.accept_missing_pages(id);
    let saved = s.save_bytes(id).unwrap();
    assert!(!holds(&saved, "HaloPDFPart"));
    let (s, id) = open(&saved, None);
    assert_eq!(report(&s, id), DamageReport::default());
}
