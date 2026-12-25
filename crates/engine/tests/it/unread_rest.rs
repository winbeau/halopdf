//! What can't be read and no page shows as missing: bookmarks, attachments, tags, form fields and the like, and fonts and
//! colours, which are replaced. A file written anew would be without them, so the user is asked first and told what they are.

use std::sync::Arc;

use halopdf_engine::{DocId, Edit, EditError, FieldConflicts, PagesMissing, Protection, RestKind, Session, SplitBy, UnreadRest, print};

use crate::support::pdf;

/// A stream whose dictionary breaks off: nothing can be read of it.
const BAD: &str = "<< /Length 3 /Kind (cut >>\nstream\nq Q\nendstream";
const TEXT: &str = "BT /F1 24 Tf 20 150 Td (Shown) Tj ET";

/// Two pages, objects 4 and 5, the first with `page` in its dictionary and drawn by `content` after a line of text. The
/// objects `own` are those from 10 on.
fn file(catalog: &str, trailer: &str, page: &str, content: &str, own: &[&str]) -> Arc<Vec<u8>> {
    let text = |s: &str| s.as_bytes().to_vec();
    let fonts = "/Font << /F1 3 0 R >>";
    let first = if page.contains("/Resources") { page.to_string() } else { format!("/Resources << {fonts} >> {page}") };
    let mut bodies = vec![
        text(&format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>")),
        text("<< /Type /Pages /Kids [4 0 R 5 0 R] /Count 2 /MediaBox [0 0 200 300] >>"),
        text("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
        text(&format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R {first} >>")),
        text(&format!("<< /Type /Page /Parent 2 0 R /Contents 7 0 R /Resources << {fonts} >> >>")),
        pdf::stream("", format!("{TEXT}\n{content}")),
        pdf::stream("", TEXT),
    ];
    bodies.resize(9, text("null"));
    bodies.extend(own.iter().map(|body| text(body)));
    Arc::new(pdf::build(&bodies, trailer))
}

fn rest(kind: RestKind, pages: &[usize]) -> UnreadRest {
    UnreadRest { kind, pages: pages.to_vec() }
}

type Case = (&'static str, Arc<Vec<u8>>, UnreadRest);

/// One thing that can't be read, and what it is told as.
fn cases() -> Vec<Case> {
    use RestKind::{Attachments, Bookmarks, Destinations, Fields, Layers, Other, PageLabels, Properties, Tags};
    let document = |what, kind, catalog: &str, own: &[&str]| (what, file(catalog, "", "", "", own), rest(kind, &[]));
    let mut cases = vec![
        document("the bookmarks", Bookmarks, "/Outlines 10 0 R", &[BAD]),
        document(
            "the first of two bookmarks",
            Bookmarks,
            "/Outlines 10 0 R",
            &["<< /First 11 0 R /Last 12 0 R /Count 2 >>", BAD, "<< /Title (B) /Parent 10 0 R /Prev 11 0 R /Dest [4 0 R /Fit] >>"],
        ),
        document(
            "what a bookmark does",
            Bookmarks,
            "/Outlines 10 0 R",
            &["<< /First 11 0 R /Last 11 0 R /Count 1 >>", "<< /Title (A) /Parent 10 0 R /A 12 0 R >>", BAD],
        ),
        document("the list of attached files", Attachments, "/Names << /EmbeddedFiles 10 0 R >>", &[BAD]),
        document(
            "an attached file",
            Attachments,
            "/Names << /EmbeddedFiles 10 0 R >>",
            &["<< /Names [(a.txt) 11 0 R] >>", "<< /Type /Filespec /F (a.txt) /EF << /F 12 0 R >> >>", BAD],
        ),
        document("a file that belongs to the document", Attachments, "/AF [10 0 R]", &[BAD]),
        document("the tags", Tags, "/StructTreeRoot 10 0 R", &[BAD]),
        document(
            "a tag",
            Tags,
            "/StructTreeRoot 10 0 R",
            &["<< /Type /StructTreeRoot /K 11 0 R >>", "<< /S /Document /P 10 0 R /K [12 0 R] >>", BAD],
        ),
        document("the destinations", Destinations, "/Names << /Dests 10 0 R >>", &[BAD]),
        document("the destinations of an old file", Destinations, "/Dests 10 0 R", &[BAD]),
        document("a part of the destinations", Destinations, "/Names << /Dests 10 0 R >>", &["<< /Kids [11 0 R] >>", BAD]),
        document("the form", Fields, "/AcroForm 10 0 R", &[BAD]),
        document("a form field", Fields, "/AcroForm << /Fields [10 0 R] >>", &[BAD]),
        document("the layers", Layers, "/OCProperties 10 0 R", &[BAD]),
        document("a layer", Layers, "/OCProperties << /OCGs [10 0 R] /D << >> >>", &[BAD]),
        document("the page labels", PageLabels, "/PageLabels 10 0 R", &[BAD]),
        document("the properties", Properties, "/Metadata 10 0 R", &[BAD]),
        document("the list of names", Other, "/Names 10 0 R", &[BAD]),
        document("what the document does when it opens", Other, "/OpenAction 10 0 R", &[BAD]),
        ("the title and author", file("", "/Info 10 0 R", "", "", &[BAD]), rest(Properties, &[])),
    ];
    let widget = "<< /Type /Annot /Subtype /Widget /Rect [10 10 90 30] /P 4 0 R /Parent 11 0 R >>";
    cases.push(("the field of a box", file("/AcroForm << /Fields [] >>", "", "/Annots [10 0 R]", "", &[widget, BAD]), rest(Fields, &[0])));
    let attached = "/Annots [<< /Type /Annot /Subtype /FileAttachment /Rect [10 10 30 30] /FS 10 0 R >>]";
    cases.push(("a file attached to a page", file("", "", attached, "", &[BAD]), rest(Attachments, &[0])));
    let form = "/AcroForm << /Fields [11 0 R] >>";
    cases.push(("a field of the form with a box", file(form, "", "/Annots [10 0 R]", "", &[widget, BAD]), rest(Fields, &[0])));
    cases.extend(on_pages());
    cases
}

/// [`cases`] that are on the first page.
fn on_pages() -> Vec<Case> {
    use RestKind::{Colours, Fonts, Page};
    let drawn = |what, kind, list: &str, content: &str, own: &[&str]| {
        (what, file("", "", &format!("/Resources << /Font << /F1 3 0 R /F2 3 0 R >> {list} >>"), content, own), rest(kind, &[0]))
    };
    let font = |what, own: &[&str]| {
        let resources = "/Resources << /Font << /F1 3 0 R /F2 10 0 R >> >>";
        (what, file("", "", resources, "BT /F2 24 Tf 20 100 Td (Other) Tj ET", own), rest(Fonts, &[0]))
    };
    let own = "<< /Type /Font /Subtype /TrueType /BaseFont /Own /FirstChar 32 /LastChar 33 /Widths [500 500] /FontDescriptor 11 0 R >>";
    let picture = pdf::stream("/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace 11 0 R /BitsPerComponent 8", "x");
    let picture = String::from_utf8(picture).unwrap();
    let square = "/CS cs 0.5 scn 20 20 60 60 re f";
    vec![
        font("a font", &[BAD]),
        font("the description of a font", &[own, BAD]),
        font("the letters of a font", &[own, "<< /Type /FontDescriptor /FontName /Own /Flags 32 /FontFile2 12 0 R >>", BAD]),
        font("the inner font of a font", &["<< /Type /Font /Subtype /Type0 /BaseFont /Own /Encoding /Identity-H /DescendantFonts [11 0 R] >>", BAD]),
        font("the way back from a font to its text", &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 11 0 R >>", BAD]),
        drawn("a colour space", Colours, "/ColorSpace << /CS 10 0 R >>", square, &[BAD]),
        drawn("the profile of a colour space", Colours, "/ColorSpace << /CS [/ICCBased 10 0 R] >>", square, &[BAD]),
        drawn("the colours used for plain ones", Colours, "/ColorSpace << /DefaultRGB 10 0 R >>", "1 0 0 rg 20 20 60 60 re f", &[BAD]),
        drawn("the colours of a picture", Colours, "/XObject << /Im 10 0 R >>", "q 60 0 0 60 20 20 cm /Im Do Q", &[&picture, BAD]),
        ("what a link does", file("", "", "/Annots [<< /Type /Annot /Subtype /Link /Rect [10 10 90 30] /A 10 0 R >>]", "", &[BAD]), rest(Page, &[0])),
        ("the small picture of a page", file("", "", "/Thumb 10 0 R", "", &[BAD]), rest(Page, &[0])),
    ]
}

fn open(bytes: &Arc<Vec<u8>>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
    (s, id)
}

/// What a refusal that the interface asks about says is missing.
fn asked<T: std::fmt::Debug>(what: &str, written: Result<T, EditError>) -> PagesMissing {
    match written {
        Err(EditError::MissingPages(missing)) => missing,
        other => panic!("{what}: not asked: {other:?}"),
    }
}

/// `file` lacks nothing it knows of, and has none of our marks.
fn assert_whole(what: &str, file: &Arc<Vec<u8>>) {
    let (s, id) = open(file);
    if let Err(e) = s.save_full_bytes(id) {
        panic!("{what}: {e}");
    }
    let doc = halopdf_cos::Document::open(file.clone()).unwrap();
    let catalog = doc.get(doc.root().unwrap());
    let ours = catalog.as_dict().unwrap().iter().any(|(key, _)| key.starts_with(b"HaloPDF"));
    assert!(!ours, "{what}: the mark stays out of the user's file");
}

#[test]
fn what_no_page_shows_as_missing_is_told_and_not_written_off_unasked() {
    for (what, bytes, told) in cases() {
        let (mut s, id) = open(&bytes);
        let expected = |keeps| PagesMissing { source: None, places: Vec::new(), rest: vec![told.clone()], ordinary_save_keeps: keeps };
        assert_eq!(asked(what, s.save_full_bytes(id)), expected(true), "{what}");
        assert_eq!(asked(what, s.reduced_bytes(id)), expected(true), "{what}");
        s.apply(id, Edit::RotatePages { pages: vec![1], degrees: 90 }).unwrap();
        let saved = s.save_bytes(id).unwrap();
        assert!(saved.starts_with(&bytes), "{what}: an ordinary save appends");
        let (again, copy) = open(&saved);
        assert_eq!(asked(what, again.save_full_bytes(copy)), expected(true), "{what}: and keeps it");
        s.apply(id, Edit::Protect(Protection { permissions_password: Some("owner".into()), ..Protection::default() })).unwrap();
        assert_eq!(asked(what, s.save_bytes(id)), expected(false), "{what}: with a password the file is written anew");
        s.undo(id).unwrap();
        s.accept_missing_pages(id);
        let written = s.save_full_bytes(id).unwrap();
        assert_whole(what, &written);
        assert_eq!((pdf::text(&written, 0), pdf::text(&written, 1)), (pdf::text(&bytes, 0), "Shown".into()), "{what}");
    }
}

/// The check of a document that was just opened names it, and no longer once it is deleted. A recovered copy says so too.
#[test]
fn the_check_of_an_opened_document_names_what_no_page_shows_as_missing() {
    let found = |s: &Session, id: DocId| s.get(id).unwrap().page_check().unwrap().report();
    for (what, bytes, told) in cases() {
        let (mut s, id) = open(&bytes);
        let report = found(&s, id);
        assert_eq!((report.rest.as_slice(), report.is_empty()), (std::slice::from_ref(&told), false), "{what}");
        s.apply(id, Edit::RotatePages { pages: vec![1], degrees: 90 }).unwrap();
        let (again, copy) = open(&s.recovery_snapshot(id).unwrap().bytes);
        assert_eq!(found(&again, copy).rest, std::slice::from_ref(&told), "{what}: recovered");
        if !told.pages.is_empty() {
            s.apply(id, Edit::DeletePages { pages: told.pages.clone() }).unwrap();
            assert!(found(&s, id).rest.iter().all(|rest| rest.pages.is_empty()), "{what}: its page is gone");
        }
    }
    let (s, id) = open(&Arc::new(pdf::pages(3, "")));
    assert!(found(&s, id).is_empty());
}

/// The copy kept for a crash still says so, through edits and a second crash, also when it was written without it.
#[test]
fn a_recovered_copy_still_says_what_is_missing() {
    // Without cross-reference data the copy is written anew. With it the deletion is appended, and only a save writes anew.
    let mut copies = cases();
    copies.extend(cases().into_iter().map(|(what, bytes, told)| (what, pdf::without_table(&bytes), told)));
    // The trailer, which names it, went with the table.
    copies.retain(|(what, bytes, _)| *what != "the title and author" || bytes.ends_with(b"%%EOF\n"));
    for (what, bytes, told) in copies {
        let (mut s, mut id) = open(&bytes);
        s.apply(id, Edit::DeletePages { pages: vec![1] }).unwrap();
        for crash in ["none yet", "the first", "the second"] {
            let missing = asked(what, s.save_bytes(id));
            assert_eq!(missing.rest, std::slice::from_ref(&told), "{what}: {crash}");
            assert!(missing.places.is_empty() && !missing.ordinary_save_keeps, "{what}: {crash}");
            s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
            let copy = s.recovery_snapshot(id).unwrap().bytes;
            (s, id) = open(&copy);
            s.mark_recovered(id, Some("/docs/a.pdf".into()));
        }
        let printed = s.print_pdf(id, &print::Settings { pages: vec![0], ..Default::default() }).unwrap();
        s.accept_missing_pages(id);
        let written = [
            ("save", s.save_bytes(id).unwrap()),
            ("save as", s.save_full_bytes(id).unwrap()),
            ("optimize", s.reduced_bytes(id).unwrap().0),
            ("extract", s.extract(id, &[0]).unwrap()),
            ("print", Arc::new(printed)),
        ];
        for (way, file) in &written {
            assert_whole(&format!("{what}: {way}"), file);
        }
    }
}

/// The page looks the same whether what it draws with can't be read or is left out of the copy that is shown.
#[test]
fn a_page_looks_the_same_in_a_copy_that_says_what_is_missing() {
    for (what, bytes, _) in on_pages() {
        let without_table = pdf::without_table(&bytes);
        let (mut s, id) = open(&without_table);
        s.apply(id, Edit::DeletePages { pages: vec![1] }).unwrap();
        let shown = &s.get(id).unwrap().bytes;
        assert!(!shown.starts_with(&without_table), "{what}: written anew");
        assert_eq!(pdf::render(shown, 0, 1.0), pdf::render(&bytes, 0, 1.0), "{what}");
    }
}

/// Some of the pages are no claim to have what belongs to the document, and what copies of pages never take along is not
/// missed in them.
#[test]
fn copies_of_pages_ask_about_what_they_would_have() {
    for (what, bytes, told) in cases() {
        let (s, id) = open(&bytes);
        assert_whole(what, &s.extract(id, &[1]).unwrap());
        let on_page = !told.pages.is_empty();
        let copied = on_page || !matches!(told.kind, RestKind::Tags | RestKind::Properties | RestKind::Other);
        assert_eq!(s.extract(id, &[0]).is_err(), on_page, "{what}: the first page");
        if !copied {
            assert_whole(what, &s.extract(id, &[1, 0]).unwrap());
            assert!(s.split(id, &SplitBy::PageCount(1)).is_ok(), "{what}");
            continue;
        }
        assert_eq!(asked(what, s.extract(id, &[1, 0])).rest, std::slice::from_ref(&told), "{what}");
        assert_eq!(asked(what, s.split(id, &SplitBy::PageCount(1))).rest, std::slice::from_ref(&told), "{what}");
        let (mut into, dest) = open(&Arc::new(pdf::pages(1, "")));
        let sources = [("b.pdf".to_string(), bytes.clone())];
        let whole = Edit::InsertPagesFrom { name: "b.pdf".into(), bytes: bytes.clone(), pages: None, at: 0, field_conflicts: FieldConflicts::Rename };
        for missing in [asked(what, into.combine(&sources)), asked(what, into.apply(dest, whole.clone()))] {
            assert_eq!((missing.source.as_deref(), &missing.rest), (Some("b.pdf"), &vec![told.clone()]), "{what}");
            assert_eq!(missing.is_of(&bytes), Some(true), "{what}: the file it is about");
            assert_eq!(missing.is_of(&Arc::new(pdf::pages(1, ""))), Some(false), "{what}: another of the same name");
        }
        into.accept_missing_pages_in(&bytes);
        assert_whole(what, &into.combine(&sources).unwrap());
        into.apply(dest, whole).unwrap();
        assert_whole(what, &into.save_bytes(dest).unwrap());
    }
}

/// Pages taken out one by one, as a book split into its pages is, are each looked through alone, not the whole book every time.
#[test]
fn taking_one_page_reads_only_what_it_leads_to() {
    use halopdf_cos::Document;
    let (s, id) = open(&Arc::new(pdf::pages(400, "")));
    s.extract(id, &[0]).unwrap();
    let before = Document::loads_on_this_thread();
    s.extract(id, &[200]).unwrap();
    let read = Document::loads_on_this_thread() - before;
    assert!(read < 200, "{read} objects of a book of 400 pages were read again for one of them");
}

/// Everything of these can be read, or was never in the file.
#[test]
fn sound_documents_are_written_without_a_question() {
    let link = "/Annots [<< /Type /Annot /Subtype /Link /Rect [10 10 90 30] /A 97 0 R /Dest [98 0 R /Fit] >> 99 0 R] /Thumb 96 0 R";
    let catalog = "/Outlines 10 0 R /Names << /Dests 95 0 R /EmbeddedFiles 94 0 R >> /StructTreeRoot 93 0 R /AcroForm << /Fields [92 0 R] >>";
    let bookmark = "<< /Title (A) /Parent 10 0 R /Next 91 0 R /Dest [4 0 R /Fit] >>";
    let bytes = file(catalog, "/Info 90 0 R", link, "", &["<< /First 11 0 R /Last 11 0 R /Count 1 >>", bookmark]);
    assert_whole("names for objects the file doesn't have", &bytes);
    let (s, id) = open(&bytes);
    assert_whole("optimized", &s.reduced_bytes(id).unwrap().0);
    assert_whole("copied", &s.extract(id, &[0, 1]).unwrap());
}

/// Two pages and the same thing on both, and one thing of each other kind: all of it in one question.
#[test]
fn everything_is_told_at_once_with_its_pages() {
    let own = [BAD, BAD, BAD, "<< /Font << /F1 12 0 R >> >>"];
    let text = String::from_utf8(file("/Outlines 10 0 R /AcroForm 11 0 R", "", "/Thumb 13 0 R", "", &own).to_vec()).unwrap();
    let shared = text.replace("/Contents 7 0 R /Resources << /Font << /F1 3 0 R >> >>", "/Contents 7 0 R /Resources 13 0 R /Thumb 13 0 R");
    assert_ne!(text, shared);
    // The objects moved: the table is built again.
    let bodies: Vec<&str> = shared.split(" 0 obj\n").skip(1).map(|o| &o[..o.rfind("\nendobj\n").unwrap()]).collect();
    let bytes = Arc::new(pdf::build(&bodies, ""));
    let (s, id) = open(&bytes);
    let missing = asked("all of it", s.save_full_bytes(id));
    assert_eq!(missing.rest, [rest(RestKind::Fonts, &[1]), rest(RestKind::Bookmarks, &[]), rest(RestKind::Fields, &[])]);
    assert_eq!(
        missing.to_string(),
        "These can't be read in full: the fonts on page 2, the bookmarks, the form fields. A newly written file would not have them. An ordinary save over the original file still works and keeps them."
    );
    let (s, id) = open(&on_pages()[0].1);
    assert_eq!(
        asked("a font", s.save_full_bytes(id)).to_string(),
        "Page 1 has content that can't be read. Not read in full: the fonts. A newly written file would not have them. An ordinary save over the original file still works and keeps them."
    );
}

/// Something that several pages lead to is told with all of them.
#[test]
fn what_pages_share_is_told_with_each_of_them() {
    let link = "<< /Type /Annot /Subtype /Link /Rect [10 10 90 30] /A 11 0 R >>";
    let text = String::from_utf8(file("", "", "/Annots [10 0 R]", "", &[link, BAD]).to_vec()).unwrap();
    let both = text.replace("/Contents 7 0 R /Resources", "/Annots [10 0 R] /Contents 7 0 R /Resources");
    assert_ne!(text, both);
    let bodies: Vec<&str> = both.split(" 0 obj\n").skip(1).map(|o| &o[..o.rfind("\nendobj\n").unwrap()]).collect();
    let (s, id) = open(&Arc::new(pdf::build(&bodies, "")));
    assert_eq!(asked("a link", s.save_full_bytes(id)).rest, [rest(RestKind::Page, &[0, 1])]);
}
