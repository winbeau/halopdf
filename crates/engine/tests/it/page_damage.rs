//! A page whose content can't be read in full is found, so that the user hears of it: the page view
//! draws what it can, and a blank or half-drawn page looks like any other.

use std::sync::Arc;

use halopdf_engine::{DamagedPage, Edit, PageDamage, Session, print};

use crate::support::pdf;

const SHOWN: &str = "BT /F1 24 Tf 20 150 Td (Shown) Tj ET";

/// Three pages: a sound one, one whose `/Contents` is `contents`, a sound one. `own` are the
/// bodies of the objects from 10 on.
pub fn document(contents: &str, own: &[Vec<u8>]) -> Vec<u8> {
    let page = |contents: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> {contents} >>").into_bytes()
    };
    let mut bodies = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        page("/Contents 7 0 R"),
        page(contents),
        page("/Contents [7 0 R 8 0 R]"),
        pdf::stream("", SHOWN),
        pdf::stream("", "0 0 10 10 re f"),
        b"null".to_vec(),
    ];
    bodies.extend_from_slice(own);
    pdf::build(&bodies, "")
}

fn found(file: Vec<u8>) -> Vec<DamagedPage> {
    found_in(&Arc::new(file), None)
}

pub fn found_in(file: &Arc<Vec<u8>>, password: Option<&str>) -> Vec<DamagedPage> {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("damaged.pdf", None, file.clone(), password).unwrap();
    let check = s.get(id).unwrap().page_check().expect("the document can be edited");
    // The interface runs it on a thread of its own.
    std::thread::spawn(move || check.run()).join().unwrap()
}

fn flate(text: &str) -> Vec<u8> {
    halopdf_filters::encode_flate(text.as_bytes())
}

/// Whether a file written anew can hold the page as damaged as it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// The bytes are at hand, whatever they are worth.
    AsItIs,
    /// There is nothing to write.
    Never,
}
use Written::{AsItIs, Never};

/// What is wrong, a [`document`] with it on its second page, and how much of that page is lost.
type Damaged = (&'static str, Vec<u8>, PageDamage, Written);

/// `text`, a file whose objects were changed in place, with a table for where they are now.
fn rebuilt(text: &str) -> Vec<u8> {
    let bodies: Vec<&str> = text.split(" 0 obj\n").skip(1).map(|o| &o[..o.rfind("\nendobj\n").unwrap()]).collect();
    pdf::build(&bodies, "")
}

/// The table of `file` ([`pdf::build`]) starts here.
fn table(file: &[u8]) -> usize {
    file.windows(7).rposition(|w| w == b"xref\n0 ").unwrap()
}

/// `file` with object `num` called free by the only table it has.
fn called_free(mut file: Vec<u8>, num: usize) -> Vec<u8> {
    let table = table(&file);
    let rows = table + 7 + file[table + 7..].iter().position(|b| *b == b'\n').unwrap() + 1;
    file[rows + 20 * num..][..18].copy_from_slice(b"0000000000 00001 f");
    file
}

/// `file` with an update that frees object `num`, as an editor takes one out: the old bytes stay.
fn deleted(mut file: Vec<u8>, num: usize) -> Vec<u8> {
    let (table, section) = (table(&file), file.len());
    let size = num + 1;
    file.extend_from_slice(
        format!("xref\n{num} 1\n0000000000 00001 f \ntrailer\n<< /Size {size} /Root 1 0 R /Prev {table} >>\nstartxref\n{section}\n%%EOF\n")
            .as_bytes(),
    );
    file
}

pub fn damaged() -> Vec<Damaged> {
    let called_free = |contents: &str| called_free(document(contents, &[pdf::stream("", SHOWN)]), 10);
    let long: String = (0..400).map(|i| format!("{} {} m {} 200 l S\n", i, i * 7 % 200, i * 13 % 200)).collect();
    let whole = flate(&long);
    let mut torn = whole.clone();
    torn.truncate(whole.len() / 2);
    let coded = |data: &[u8]| pdf::stream("/Filter /FlateDecode", data);
    let own = vec![
        ("an object that is none", "/Contents 10 0 R", vec![b"not a pdf object".to_vec()], PageDamage::Whole, Never),
        ("a list cut short", "/Contents 10 0 R", vec![b"[7 0 R ".to_vec()], PageDamage::Whole, Never),
        ("no stream at all", "/Contents 10 0 R", vec![b"(text)".to_vec()], PageDamage::Whole, AsItIs),
        ("an object the file doesn't list", "/Contents 99 0 R", vec![], PageDamage::Whole, Never),
        ("data that isn't what its filter says", "/Contents 10 0 R", vec![coded(b"\xff\xff\xff\xff not deflate")], PageDamage::Whole, AsItIs),
        ("a filter there is no reader for", "/Contents 10 0 R", vec![pdf::stream("/Filter /NoSuchDecode", SHOWN)], PageDamage::Whole, AsItIs),
        ("a stream torn halfway", "/Contents 10 0 R", vec![coded(&torn)], PageDamage::Partial, AsItIs),
        ("one stream of two gone", "/Contents [7 0 R 99 0 R]", vec![], PageDamage::Partial, Never),
        (
            "one stream of two unreadable",
            "/Contents [7 0 R 10 0 R]",
            vec![b"<< /Length 3 /Kind (cut >>\nstream\nq Q\nendstream".to_vec()],
            PageDamage::Partial,
            Never,
        ),
        ("another generation of an object", "/Contents 7 3 R", vec![], PageDamage::Whole, Never),
        ("another generation of one of two", "/Contents [7 0 R 8 3 R]", vec![], PageDamage::Partial, Never),
        (
            "garbled instructions",
            "/Contents 10 0 R",
            vec![pdf::stream("", format!("{SHOWN}\n<2<2B>-1<2C>- 4326>-1<2C>)) q Q"))],
            PageDamage::Partial,
            AsItIs,
        ),
    ];
    let mut cases: Vec<Damaged> =
        own.into_iter().map(|(what, contents, own, damage, written)| (what, document(contents, &own), damage, written)).collect();
    let bad = b"<< /Length 3 /Kind (cut >>\nstream\nq Q\nendstream".to_vec();
    let drawn_with = |contents: &str, resources: &str, own: &[Vec<u8>]| {
        let page = document(&format!("{contents} /Rest 0"), own);
        let from = format!("/Resources << /Font << /F1 3 0 R >> >> {contents} /Rest 0");
        rebuilt(&String::from_utf8(page).unwrap().replace(&from, &format!("/Resources {resources} {contents}")))
    };
    let with = |resources: &str, own: &[Vec<u8>]| drawn_with("/Contents 7 0 R", resources, own);
    cases.push(("the list of resources", with("10 0 R", &[b"<< /Font << /F1 3 0 R >>".to_vec()]), PageDamage::Partial, Never));
    cases.push(("the list of pictures", with("<< /XObject 10 0 R >>", &[b"<< /Im1 7 0 R".to_vec()]), PageDamage::Partial, Never));
    cases.push(("a picture", with("<< /XObject << /Im1 10 0 R >> >>", &[bad]), PageDamage::Partial, Never));
    // What a drawing on the page draws, like the page's own content: a save keeps it as it is.
    let torn = |kind: &str| torn_drawing(kind, &torn);
    let drawing = |more: &str, data: &str| pdf::stream(&format!("/Type /XObject /Subtype /Form /BBox [0 0 200 200] {more}"), data);
    let garbled = format!("{long}\n<2<2B>-1<2C>- 4326>-1<2C>)) q Q");
    let form = "/Type /XObject /Subtype /Form";
    for (what, own) in [
        ("a drawing torn halfway", vec![torn(form), pdf::stream("", "/Im1 Do")]),
        ("a drawing with garbled instructions", vec![drawing("", &garbled), pdf::stream("", "/Im1 Do")]),
        (
            "a drawing torn halfway in another one",
            vec![drawing("/Resources << /XObject << /Im2 12 0 R >> >>", "/Im2 Do"), pdf::stream("", "/Im1 Do"), torn(form)],
        ),
    ] {
        let resources = "<< /Font << /F1 3 0 R >> /XObject << /Im1 10 0 R >> >>";
        cases.push((what, drawn_with("/Contents [7 0 R 11 0 R]", resources, &own), PageDamage::Partial, AsItIs));
    }
    let own = [torn("/PatternType 1 /PaintType 1 /TilingType 1 /XStep 200 /YStep 200"), pdf::stream("", "/Pattern cs /P1 scn 0 0 9 9 re f")];
    let resources = "<< /Font << /F1 3 0 R >> /Pattern << /P1 10 0 R >> >>";
    cases.push(("a pattern torn halfway", drawn_with("/Contents [7 0 R 11 0 R]", resources, &own), PageDamage::Partial, AsItIs));
    cases.push(("an object called free that is there", called_free("/Contents 10 0 R"), PageDamage::Whole, Never));
    cases.push(("one of two called free that is there", called_free("/Contents [7 0 R 10 0 R]"), PageDamage::Partial, Never));
    cases
}

/// A drawing whose compressed instructions, the first part of `data`, break off, written in letters.
fn torn_drawing(kind: &str, data: &[u8]) -> Vec<u8> {
    let data: String = data.iter().map(|b| format!("{b:02x}")).chain([">".to_string()]).collect();
    pdf::stream(&format!("{kind} /BBox [0 0 200 200] /Resources << >> /Filter [/ASCIIHexDecode /FlateDecode]"), data)
}

/// So does the look of a comment that breaks off, on the page the comment is on.
#[test]
fn a_page_with_a_comment_whose_look_breaks_off_is_found() {
    let look = flate(&(0..400).map(|i| format!("{} {} m {} 200 l S\n", i, i * 7 % 200, i * 13 % 200)).collect::<String>());
    let stamp = "/Contents 7 0 R /Annots [<< /Type /Annot /Subtype /Stamp /Rect [9 9 99 99] /AP << /N 10 0 R >> >>]";
    for (length, expected) in [(look.len(), vec![]), (look.len() / 2, vec![DamagedPage { page: 1, damage: PageDamage::Partial }])] {
        let file = Arc::new(document(stamp, &[torn_drawing("/Type /XObject /Subtype /Form", &look[..length])]));
        assert_eq!(found_in(&file, None), expected);
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("a.pdf", None, file, None).unwrap();
        s.apply(id, Edit::SetInfo { key: "Title".into(), value: "T".into() }).unwrap();
        assert_eq!(found_in(&s.save_full_bytes(id).unwrap(), None), expected, "a new file has it as it is, and nothing is asked");
    }
}

#[test]
fn a_page_with_content_that_cannot_be_read_is_found() {
    for (what, file, damage, _) in damaged() {
        assert_eq!(found(file), [DamagedPage { page: 1, damage }], "{what}");
    }
    assert_eq!(found(document("/Contents 10 0 R", &[pdf::stream("", SHOWN)])), [], "a sound page");
}

/// Pages that are empty, or written in ways a strict reader would frown at, with nothing missing:
/// what they are, and a [`document`] with such a second page.
pub fn untidy() -> Vec<(&'static str, Vec<u8>)> {
    let one = |contents: &str, own: Vec<u8>| document(contents, &[own]);
    let shown = || pdf::stream("", SHOWN);
    let own: Vec<(&str, &str, Vec<Vec<u8>>)> = vec![
        ("no contents", "", vec![]),
        ("an empty list", "/Contents []", vec![]),
        ("an empty stream", "/Contents 10 0 R", vec![pdf::stream("", "")]),
        ("null", "/Contents null", vec![]),
        ("an object written as null", "/Contents [7 0 R 9 0 R]", vec![]),
        ("compressed", "/Contents 10 0 R", vec![pdf::stream("/Filter /FlateDecode", flate(SHOWN))]),
        // Its last four bytes check the data. Some writers get them wrong, and readers don't mind.
        (
            "a wrong checksum",
            "/Contents 10 0 R",
            vec![pdf::stream("/Filter /FlateDecode", {
                let mut data = flate(SHOWN);
                let end = data.len();
                data[end - 4..].fill(0);
                data
            })],
        ),
        // A text object that goes on in the next stream.
        (
            "a list split between instructions",
            "/Contents [10 0 R 11 0 R]",
            vec![pdf::stream("", "BT /F1 24 Tf 20 150 Td"), pdf::stream("", "(Shown) Tj ET")],
        ),
        ("a picture in the content", "/Contents 10 0 R", vec![pdf::stream("", "q 9 0 0 9 9 9 cm BI /W 2 /H 2 /CS /G /BPC 8 ID \x01(<\x02 EI Q")]),
    ];
    let mut cases: Vec<(&str, Vec<u8>)> = own.into_iter().map(|(what, contents, own)| (what, document(contents, &own))).collect();
    let page = document("/Contents 7 0 R /Rest 0", &[]);
    let unused = String::from_utf8(page)
        .unwrap()
        .replace("/F1 3 0 R >> >> /Contents 7 0 R /Rest 0", "/F1 3 0 R /F2 99 0 R >> /XObject 98 0 R >> /Contents 7 0 R");
    cases.push(("resources the file doesn't have", rebuilt(&unused)));
    let drawn =
        String::from_utf8(document("/Contents 7 0 R /Rest 0", &[pdf::stream("/Subtype /Form /BBox [0 0 9 9]", "0 0 9 9 re f\nq Q ")])).unwrap();
    let drawn = drawn.replace("/F1 3 0 R >> >> /Contents 7 0 R /Rest 0", "/F1 3 0 R >> /XObject << /Im1 10 0 R >> >> /Contents 7 0 R");
    cases.push(("a sound drawing", rebuilt(&drawn)));
    // What an editor that appends to the file leaves of content it took out.
    cases.push(("content deleted by an update", deleted(one("/Contents 10 0 R", shown()), 10)));
    cases.push(("one of two deleted by an update", deleted(one("/Contents [7 0 R 10 0 R]", shown()), 10)));
    cases.push(("a free number with nothing there", deleted(document("/Contents 10 0 R", &[]), 10)));
    cases.push(("an empty stream called free", called_free(one("/Contents 10 0 R", pdf::stream("", "")), 10)));
    cases.push(("null called free", called_free(one("/Contents 10 0 R", b"null".to_vec()), 10)));
    cases
}

#[test]
fn pages_that_are_empty_or_untidy_but_whole_are_not_called_damaged() {
    for (what, file) in untidy() {
        assert_eq!(found(file), [], "{what}");
    }
}

/// Content that is read here but not by the page view leaves a page blank on screen, whatever else
/// finds it: the user is told. Nothing is lost, so saves go through, and one that writes the
/// file anew mends the page.
#[test]
fn content_that_only_the_page_view_cannot_read_is_found() {
    let stray = |data: &str| format!("<< /Length {} foo >>\nstream\n{data}\nendstream", data.len()).into_bytes();
    for (contents, damage, shown) in [("/Contents 10 0 R", PageDamage::Whole, ""), ("/Contents [8 0 R 10 0 R]", PageDamage::Partial, "")] {
        let file = Arc::new(document(contents, &[stray(SHOWN)]));
        assert_eq!(pdf::text(&file, 1), shown, "{contents}: what the page shows");
        assert_eq!(found_in(&file, None), [DamagedPage { page: 1, damage }], "{contents}");
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("a.pdf", None, file.clone(), None).unwrap();
        s.apply(id, Edit::SetInfo { key: "Title".into(), value: "T".into() }).unwrap();
        let appended = s.save_bytes(id).unwrap();
        assert!(appended.starts_with(&file));
        assert_eq!(found_in(&appended, None), [DamagedPage { page: 1, damage }], "{contents}: an ordinary save changes nothing");
        let anew = s.save_full_bytes(id).unwrap();
        assert_eq!((found_in(&anew, None), pdf::text(&anew, 1)), (vec![], "Shown".into()), "{contents}: a new file");
    }
}

/// A font that can't be read takes no content with it: the text is drawn with another one, and a
/// new file reads the same. Its page isn't called damaged, but before a file is written without the
/// font the user is asked, once for all the pages that share it.
#[test]
fn a_page_whose_font_cannot_be_read_can_be_saved() {
    let file = String::from_utf8(document("/Contents 7 0 R", &[])).unwrap().replace("/BaseFont /Helvetica >>", "/BaseFont /Helvetica");
    let file = Arc::new(rebuilt(&file));
    assert_eq!(found_in(&file, None), []);
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("a.pdf", None, file.clone(), None).unwrap();
    let why = s.save_full_bytes(id).unwrap_err().to_string();
    assert!(why.starts_with("These can't be read in full: the fonts on pages 1, 2, 3. "), "{why}");
    s.accept_missing_pages(id);
    let saved = s.save_full_bytes(id).unwrap();
    assert_eq!((pdf::text(&saved, 1), pdf::text(&file, 1)), ("Shown".into(), "Shown".into()));
}

/// What a print would lack is known before it is sent, for the pages it prints and no others.
#[test]
fn a_print_says_which_of_its_pages_cannot_be_read() {
    let settings = |pages: &[usize]| print::Settings { pages: pages.to_vec(), ..print::Settings::default() };
    for (what, file, damage, _) in damaged() {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("damaged.pdf", None, Arc::new(file), None).unwrap();
        let doc = s.get(id).unwrap();
        let expected = [DamagedPage { page: 1, damage }];
        assert_eq!(doc.print_damage(&settings(&[2, 1, 0, 1])), expected, "{what}");
        assert_eq!(doc.print_damage(&settings(&[0, 2])), [], "{what}: the page isn't printed");
        let fields = print::Settings { content: print::Content::FormFieldsOnly, ..settings(&[0, 1, 2]) };
        assert_eq!(doc.print_damage(&fields), [], "{what}: no page content is printed");
        assert!(s.print_pdf(id, &settings(&[0, 1, 2])).is_ok(), "{what}: it still prints");
    }
}

/// A file that changed on disk is read again under the same document: what is said of its pages,
/// and what a save refuses, goes by the version read last.
#[test]
fn a_version_read_again_from_disk_is_judged_by_its_own_pages() {
    let sound = Arc::new(document("/Contents 8 0 R", &[]));
    for (what, file, damage, written) in damaged() {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("a.pdf", None, sound.clone(), None).unwrap();
        let check = |s: &Session| (s.get(id).unwrap().page_check().unwrap().run(), s.save_full_bytes(id).is_ok());
        assert_eq!(check(&s), (vec![], true));
        s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
        let before = s.get(id).unwrap().edit_generation();
        s.reload(id, Arc::new(file)).unwrap();
        assert_eq!(check(&s), (vec![DamagedPage { page: 1, damage }], written == AsItIs), "{what}");
        assert_ne!(s.get(id).unwrap().edit_generation(), before, "{what}: whoever keeps the old answer sees that it is old");
        s.reload(id, sound.clone()).unwrap();
        assert_eq!(check(&s), (vec![], true), "{what}: sound again");
    }
}
