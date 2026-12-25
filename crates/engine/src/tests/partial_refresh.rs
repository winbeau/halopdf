//! An edit refreshes only what it may have changed: the comments and fields it may have made look different are drawn
//! again into the display copy ([`crate::display_base`]), and turning pages reads their geometry again and no more. Here
//! edits are made at random, and after each one everything is refreshed too: both must agree.

use super::*;
use halopdf_cos::{Dict, ObjRef, Object, SaveOptions, write_incremental};
use halopdf_render::{PageRenderer, RenderRequest};

/// Six pages, two of them turned and cropped by the node above them, with comments of many kinds and form fields that
/// leave their look to the viewer, some described by objects of their own.
fn document() -> Vec<u8> {
    let mut objects: Vec<String> = vec![String::new(); 12];
    let mut add = |object: String| {
        objects.push(object);
        objects.len()
    };
    let (mut pages, mut fields) = (Vec::new(), Vec::new());
    for p in 0..6 {
        let own_look = add("<< /Type /XObject /Subtype /Form /BBox [0 0 40 20] /Length 24 >>\nstream\n0 0 1 rg 0 0 40 20 re f  \nendstream".into());
        let looks = add(format!("<< /N {own_look} 0 R >>"));
        let note = add("<< /Type /Annot /Subtype /Text /Rect [20 700 40 720] /Contents (Note) /T (Ann) /C [1 1 0] >>".into());
        let mut annots = vec![
            note,
            add(format!("<< /Type /Annot /Subtype /Popup /Parent {note} 0 R /Rect [300 700 400 760] /Open false >>")),
            add("<< /Type /Annot /Subtype /Square /Rect [20 600 80 640] /C [1 0 0] /T (Ann) /Contents (Square) >>".into()),
            add("<< /Type /Annot /Subtype /Circle /Rect [100 600 160 640] /C 11 0 R /BS 12 0 R /T (Bob) >>".into()),
            add("<< /Type /Annot /Subtype /Highlight /Rect [20 500 120 520] /QuadPoints [20 520 120 520 20 500 120 500] /C [1 1 0] >>".into()),
            add("<< /Type /Annot /Subtype /Ink /Rect [200 500 260 560] /InkList [[200 500 230 560 260 500]] /C [0 .5 0] >>".into()),
            add("<< /Type /Annot /Subtype /FreeText /Rect [20 420 200 450] /DA (0 g /Helv 12 Tf) /Contents (A text box) >>".into()),
            add("<< /Type /Annot /Subtype /Line /Rect [300 500 400 560] /L [300 500 400 560] /C [0 0 1] >>".into()),
            add(format!("<< /Type /Annot /Subtype /Square /Rect [300 600 340 620] /C [1 0 0] /AP << /N {own_look} 0 R >> >>")),
            add(format!("<< /Type /Annot /Subtype /Square /Rect [350 600 390 620] /C [1 0 0] /AP {looks} 0 R >>")),
            add("<< /Type /Annot /Subtype /Stamp /Name /Approved /Rect [400 640 560 700] >>".into()),
            add("<< /Type /Annot /Subtype /Link /Rect [20 380 60 400] /Dest [7 0 R /Fit] >>".into()),
            add(format!("<< /Type /Annot /Subtype /FileAttachment /Rect [500 20 520 40] /Contents (file {p}) /FS << /F (f{p}.txt) >> >>")),
        ];
        let widget = "/Type /Annot /Subtype /Widget /F 4";
        let value = add(format!("(value {p})"));
        for field in [
            format!("<< {widget} /FT /Tx /T (text{p}) /V {value} 0 R /Rect [20 300 200 320] /MK << /BC [0 0 0] >> >>"),
            format!("<< {widget} /FT /Tx /Ff 4096 /T (lines{p}) /V (one\\ntwo) /Rect [220 280 400 320] >>"),
            format!("<< {widget} /FT /Ch /Ff 131072 /T (choice{p}) /V (b) /Opt [(a) (b) (c)] /Rect [20 260 120 280] >>"),
            format!("<< {widget} /FT /Btn /T (check{p}) /V /Off /Rect [140 260 160 280] /MK << /CA (4) /BC [0 0 0] >> >>"),
            format!("<< {widget} /FT /Btn /Ff 65536 /T (push{p}) /Rect [180 240 260 270] /MK << /CA (Go) /BG [.8 .8 .8] >> >>"),
        ] {
            let field = add(field);
            annots.push(field);
            fields.push(field);
        }
        // A field with two widgets, whose value is on the field above them.
        let kids: Vec<usize> =
            (0..2).map(|i| add(format!("<< {widget} /Rect [{} 200 {} 220] /Parent PARENT 0 R >>", 20 + 200 * i, 180 + 200 * i))).collect();
        let parent = add(format!("<< /FT /Tx /T (twice{p}) /V (both) /Kids [{} 0 R {} 0 R] >>", kids[0], kids[1]));
        annots.extend(&kids);
        fields.push(parent);
        let list = annots.iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
        let list = if p % 2 == 0 { format!("[{list}]") } else { format!("{} 0 R", add(format!("[{list}]"))) };
        pages.push((parent, kids, list));
    }
    for (p, (parent, kids, list)) in pages.iter().enumerate() {
        for kid in kids {
            objects[kid - 1] = objects[kid - 1].replace("PARENT", &parent.to_string());
        }
        let up = if p < 2 { 9 } else { 2 };
        objects[2 + p] = format!("<< /Type /Page /Parent {up} 0 R /Resources << >> /Annots {list} >>");
    }
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm 10 0 R /PageLabels << /Nums [0 << /S /r >> 2 << /S /D >>] >> >>".into();
    objects[1] = "<< /Type /Pages /Kids [9 0 R 5 0 R 6 0 R 7 0 R 8 0 R] /Count 6 /MediaBox [0 0 600 800] >>".into();
    objects[8] = "<< /Type /Pages /Parent 2 0 R /Kids [3 0 R 4 0 R] /Count 2 /Rotate 90 /CropBox [10 10 580 780] >>".into();
    let fields = fields.iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
    objects[9] =
        format!("<< /Fields [{fields}] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>");
    objects[10] = "[0 .5 1]".into();
    objects[11] = "<< /W 3 /S /D /D [4 2] >>".into();
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// A small generator, so that a failure can be made again from its seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

enum Step {
    Make(Box<Edit>),
    Undo,
    Redo,
}

/// A change someone may make to `doc`, chosen by `dice`.
fn step(dice: &mut Dice, doc: &Document, n: usize) -> Step {
    let make = |edit| Step::Make(Box::new(edit));
    let comments = &doc.info.annotations;
    let pages = doc.info.pages.len();
    let page = dice.below(pages);
    let (at, index) = comments.get(dice.below(comments.len())).map_or((0, 0), |a| (a.page, a.index));
    let place = 50.0 + dice.below(400) as f64;
    let shape =
        |shape| make(Edit::AddAnnotation(NewAnnotation { page, shape, contents: format!("new {n}"), author: "Ann".into(), style: Style::default() }));
    let field = |kind: FormFieldKind, dice: &mut Dice| {
        let fields: Vec<_> = doc.form.iter().filter(|f| f.kind == kind).collect();
        fields.get(dice.below(fields.len())).map_or_else(String::new, |f| f.name.clone())
    };
    match dice.below(20) {
        0..=3 => make(Edit::SetFieldValue { name: field(FormFieldKind::Text, dice), value: FieldValue::Text(format!("typed {n}")) }),
        4 => make(Edit::SetFieldValue { name: field(FormFieldKind::Combo, dice), value: FieldValue::Choice(vec!["c".into()]) }),
        5 => make(Edit::SetFieldValue { name: field(FormFieldKind::CheckBox, dice), value: FieldValue::Check(n.is_multiple_of(2)) }),
        6 => shape(Shape::Rectangle { rect: [place, place, place + 60.0, place + 30.0] }),
        7 => shape(Shape::Note { at: [place, place], icon: NoteIcon::Comment }),
        8 => make(Edit::SetAnnotationContents { page: at, index, text: format!("said {n}") }),
        9 => make(Edit::DeleteAnnotation { page: at, index }),
        10 => make(Edit::MoveAnnotation { page: at, index, dx: 5.0, dy: -7.0 }),
        11 => make(Edit::StyleAnnotation { page: at, index, color: Some([0.2, 0.4, 0.6]), opacity: None, width: Some(2.0), endings: None }),
        12 | 13 => make(Edit::RotatePages { pages: vec![page, (page + 2) % pages], degrees: if n.is_multiple_of(2) { 90 } else { 180 } }),
        14 => make(Edit::SetInfo { key: "Title".into(), value: format!("title {n}") }),
        15 if pages > 3 => make(Edit::MovePages { pages: vec![page], to: 0 }),
        16 if pages > 4 && n.is_multiple_of(3) => make(Edit::DeletePages { pages: vec![page] }),
        17 => Step::Redo,
        _ => Step::Undo,
    }
}

/// `o` with everything it refers to, but not where it links. `path` are the objects it is in.
fn told(doc: &halopdf_cos::Document, o: &Object, path: &mut Vec<ObjRef>) -> String {
    let entries = |d: &Dict, path: &mut Vec<ObjRef>| {
        let mut said: Vec<String> = d
            .iter()
            .map(|(k, v)| {
                let link = matches!(k.as_slice(), b"P" | b"Parent" | b"Popup" | b"IRT" | b"Dest" | b"Kids" | b"Length");
                format!("{} {}", String::from_utf8_lossy(k), if link { "…".to_string() } else { told(doc, v, path) })
            })
            .collect();
        said.sort();
        said.join("; ")
    };
    match o {
        // Round in a circle, or deeper than any look goes.
        Object::Ref(r) if path.contains(r) || path.len() > 8 => "…".into(),
        Object::Ref(r) => {
            path.push(*r);
            let said = told(doc, &doc.get(*r), path);
            path.pop();
            said
        }
        Object::Array(items) => format!("[{}]", items.iter().map(|o| told(doc, o, path)).collect::<Vec<_>>().join(" ")),
        Object::Dict(d) => format!("<<{}>>", entries(d, path)),
        Object::Stream(s) => {
            format!("<<{}>> {:?}", entries(&s.dict, path), s.decoded().map(|b| String::from_utf8_lossy(&b).into_owned()).ok())
        }
        other => format!("{other:?}"),
    }
}

/// What each page of a display copy lists, spelled out.
fn shown(bytes: &Arc<Vec<u8>>) -> Vec<String> {
    let doc = halopdf_cos::Document::open(bytes.clone()).unwrap();
    let pages: Vec<ObjRef> = halopdf_annot::page_refs(&doc).unwrap();
    pages.iter().map(|p| doc.get(*p).as_dict().and_then(|d| d.get(b"Annots").map(|a| told(&doc, a, &mut Vec::new()))).unwrap_or_default()).collect()
}

fn pictures(doc: &Document) -> Vec<Vec<u8>> {
    let mut renderer = PageRenderer::new(doc.display.clone(), doc.config.clone());
    (0..doc.info.pages.len()).map(|page| renderer.render(RenderRequest { page, scale: 0.4, ..Default::default() }).rgba.to_vec()).collect()
}

/// What a refresh makes, spelled out: the inspection, the form, the links and the page lists of the display copy; and
/// the pages as pictures.
fn state(doc: &Document) -> (Vec<String>, Vec<Vec<u8>>) {
    let mut said = vec![format!("{:#?}", doc.info), format!("{:#?}", doc.form), format!("{:#?}", doc.links())];
    said.extend(shown(&doc.display));
    (said, pictures(doc))
}

/// [`state`] after a refresh of all of `doc` with nothing kept from before. `doc` goes on as it was.
fn state_refreshed_in_full(doc: &mut Document) -> (Vec<String>, Vec<Vec<u8>>) {
    let kept = (doc.info.clone(), doc.form.clone(), doc.display.clone(), std::mem::take(&mut doc.links), doc.places_stale);
    let editor = doc.editor.as_mut().unwrap();
    let caches = (std::mem::take(&mut editor.display), std::mem::take(&mut editor.appearances), std::mem::take(&mut editor.field_appearances));
    let working = doc.bytes.clone();
    Session::refresh(doc).unwrap();
    assert!(doc.bytes == working, "the same document writes the same working file");
    let full = state(doc);
    (doc.info, doc.form, doc.display, doc.links, doc.places_stale) = kept;
    let editor = doc.editor.as_mut().unwrap();
    (editor.display, editor.appearances, editor.field_appearances) = caches;
    full
}

#[test]
fn an_edit_shows_what_a_full_refresh_shows() {
    let updated = edits_at_random(1..=6, None);
    assert!(updated > 100, "only {updated} display copies were made from the one before");
}

/// With a page deleted every save has to write the file anew, but what is shown is still brought up to date like after any
/// other edit.
#[test]
fn an_edit_after_a_page_was_deleted_shows_what_a_full_refresh_shows() {
    let updated = edits_at_random(7..=9, Some(Edit::DeletePages { pages: vec![1] }));
    assert!(updated > 50, "only {updated} display copies were made from the one before");
}

/// Makes edits chosen by each of `seeds` after `first`, each compared with a full refresh. How many display copies were made
/// from the one before.
fn edits_at_random(seeds: std::ops::RangeInclusive<u64>, first: Option<Edit>) -> usize {
    let mut updated = 0;
    for seed in seeds {
        let mut dice = Dice(seed);
        let mut s = Session::new().with_clock(|| 1_790_000_000);
        let id = s.open("a.pdf", None, Arc::new(document()), None).unwrap();
        if let Some(first) = &first {
            s.apply(id, first.clone()).unwrap();
        }
        let mut history = Vec::new();
        for n in 0..40 {
            let before = crate::display_base::updates_on_this_thread();
            match step(&mut dice, s.get(id).unwrap(), n) {
                Step::Make(edit) => {
                    let said = format!("{edit:?}");
                    history.push(format!("{said}: {:?}", s.apply(id, *edit).err()));
                }
                Step::Undo => history.push(format!("undo: {:?}", s.undo(id))),
                Step::Redo => history.push(format!("redo: {:?}", s.redo(id))),
            }
            updated += crate::display_base::updates_on_this_thread() - before;
            let steps = || format!("seed {seed}, after {}", history.join("\n"));
            let doc = s.doc_mut(id).unwrap();
            let (said, pictures) = state(doc);
            let (full_said, full_pictures) = state_refreshed_in_full(doc);
            for (part, full) in said.iter().zip(&full_said) {
                let differ = part.lines().zip(full.lines()).find(|(a, b)| a != b);
                assert!(part == full, "{:?}\n{}", differ, steps());
            }
            assert_eq!(said.len(), full_said.len(), "{}", steps());
            assert!(pictures == full_pictures, "the pages look different: {}", steps());
        }
    }
    updated
}

/// `doc` as it is displayed, drawn in full, and the first number of the display copy's own objects.
fn drawn_in_full(
    doc: &halopdf_cos::Document,
    comments: &mut AppearanceCache,
    fields: &mut halopdf_forms::FieldAppearanceCache,
) -> (halopdf_cos::Document, u32) {
    let (mut copy, mut own) = (None, 0);
    let mut make = || {
        let (copy, first) = crate::display_base::with_room(doc);
        own = first;
        copy
    };
    halopdf_annot::draw_all_missing_appearances(doc, comments, &mut copy, &mut make);
    halopdf_forms::draw_missing_field_appearances(&halopdf_forms::form(doc), None, doc, fields, &mut copy, &mut make);
    (copy.unwrap_or_else(|| doc.clone()), own)
}

/// Whatever object of a document changes, freed or put in another's place included, the comments and fields whose look it
/// goes into are drawn again: an updated display copy shows what one drawn from nothing does.
#[test]
fn a_changed_object_is_drawn_again_wherever_it_goes_into_a_look() {
    let write = |doc: &halopdf_cos::Document| Arc::new(write_incremental(doc, &SaveOptions::default()).unwrap());
    let doc = halopdf_cos::Document::open(Arc::new(document())).unwrap();
    let (mut comments, mut fields) = (AppearanceCache::default(), halopdf_forms::FieldAppearanceCache::default());
    let (copy, own) = drawn_in_full(&doc, &mut comments, &mut fields);
    let base = crate::display_base::DisplayBase::new(&doc, &halopdf_forms::form(&doc), Some(write(&copy)), own);
    let numbers = doc.object_numbers();
    let mut dice = Dice(7);
    let (mut updated, mut in_full) = (0, 0);
    for &n in &numbers {
        for change in 0..5 {
            let r = ObjRef::new(n, 0);
            let mut next = doc.clone();
            let mut object = (*doc.get(r)).clone();
            let other = ObjRef::new(numbers[dice.below(numbers.len())], 0);
            match (change, &mut object) {
                (0, _) => next.free(r),
                (1, _) => next.set(r, (*doc.get(other)).clone()),
                (2, Object::Dict(d)) => {
                    let keys: Vec<Vec<u8>> = d.iter().map(|(k, _)| k.clone()).collect();
                    d.remove(&keys[dice.below(keys.len())]);
                    next.set(r, object);
                }
                (3, Object::Dict(d)) => {
                    d.set([&b"V"[..], b"C", b"DA", b"MK", b"AP", b"Rect", b"Opt"][dice.below(7)].to_vec(), Object::Ref(other));
                    next.set(r, object);
                }
                (_, Object::Array(items)) => {
                    let at = dice.below(items.len());
                    items[at] = if change == 4 { Object::Int(1) } else { Object::Ref(other) };
                    next.set(r, object);
                }
                (_, Object::Stream(s)) => {
                    s.dict.set(b"BBox".to_vec(), Object::Array([0, 0, 5, 5].map(Object::Int).to_vec()));
                    next.set(r, object);
                }
                _ => next.set(r, Object::String(halopdf_cos::PdfString::text("another value"))),
            }
            let form = halopdf_forms::form(&next);
            let (mut comments, mut fields) = (comments.clone(), fields.clone());
            comments.keep_unchanged();
            let Some(copy) = base.update(&next, &form, &mut comments, &mut fields) else {
                in_full += 1;
                continue;
            };
            updated += 1;
            let (full, _) = drawn_in_full(&next, &mut AppearanceCache::default(), &mut Default::default());
            let (quick, full) = (shown(&write(&copy.unwrap_or(next))), shown(&write(&full)));
            for (page, (quick, full)) in quick.iter().zip(&full).enumerate() {
                if quick != full {
                    let at = quick.bytes().zip(full.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(200);
                    let part = |s: &str| String::from_utf8_lossy(s.as_bytes().get(at..).unwrap_or_default()).chars().take(500).collect::<String>();
                    panic!("object {n}, change {change} with {other:?}, page {page}:\n{}\n\n{}", part(quick), part(full));
                }
            }
        }
    }
    assert!(updated > 4 * in_full, "{updated} updated, {in_full} drawn in full");
}

/// The links and attachments after a deleted comment move up in their page's list, and the inspection goes on naming
/// them; Undo puts them back. It named the places from before the deletion, so that saving an attachment took what had
/// moved there, or nothing.
#[test]
fn what_follows_a_deleted_comment_is_still_found() {
    let mut s = Session::new();
    let id = s.open("a.pdf", None, Arc::new(document()), None).unwrap();
    let places = |s: &Session| {
        let doc = s.get(id).unwrap();
        let cos = &doc.editor.as_ref().unwrap().cos;
        let pages = halopdf_annot::page_refs(cos).unwrap();
        let subtype = |page: usize, index: usize| {
            let list = cos.get(pages[page]).as_dict().and_then(|d| d.get(b"Annots").map(|a| cos.resolve(a))).unwrap();
            let annotation = cos.resolve(&list.as_array().unwrap()[index]);
            String::from_utf8_lossy(annotation.as_dict().unwrap().name(b"Subtype").unwrap()).into_owned()
        };
        assert!(doc.info.links.iter().all(|link| subtype(link.page, link.index) == "Link"));
        let attached = doc.info.attachments.iter().map(|a| match a.source {
            halopdf_render::AttachmentSource::Annotation { page, index } => (page, index),
            _ => panic!("every file hangs on a comment"),
        });
        let attached: Vec<(usize, usize)> = attached.collect();
        assert!(attached.iter().all(|(page, index)| subtype(*page, *index) == "FileAttachment"));
        attached
    };
    let first = places(&s);
    assert_eq!(first.len(), 6);
    s.apply(id, Edit::DeleteAnnotation { page: 0, index: 2 }).unwrap();
    let second = places(&s);
    assert_eq!((second[0], &second[1..]), ((0, first[0].1 - 1), &first[1..]));
    s.undo(id).unwrap();
    assert_eq!(places(&s), first);
}

/// Annotations written in place in their page's list have no number to be found by: a comment added after them leaves
/// them where they were, and with one deleted before them the document is read again, so that the inspection never names
/// what isn't there.
#[test]
fn annotations_written_in_the_list_itself_are_still_found() {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>",
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R << /Type /Annot /Subtype /Link /Rect [20 380 60 400] /Dest [3 0 R /Fit] >> \
         << /Type /Annot /Subtype /FileAttachment /Rect [500 20 520 40] /FS << /F (first.txt) >> >> \
         << /Type /Annot /Subtype /FileAttachment /Rect [540 20 560 40] /FS << /F (second.txt) >> >>] >>",
        "<< /Type /Annot /Subtype /Text /Rect [20 700 40 720] /Contents (one) >>",
        "<< /Type /Annot /Subtype /Text /Rect [20 600 40 620] /Contents (two) >>",
    ];
    let mut file = b"%PDF-1.7\n".to_vec();
    for (i, o) in objects.iter().enumerate() {
        file.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    file.extend_from_slice(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");
    let mut s = Session::new();
    let id = s.open("a.pdf", None, Arc::new(file), None).unwrap();
    let check = |s: &mut Session, said: &str| {
        let doc = s.doc_mut(id).unwrap();
        let named = |doc: &Document| {
            let files: Vec<_> = doc.info.attachments.iter().map(|a| (a.name.clone(), format!("{:?}", a.source))).collect();
            (doc.info.links.iter().map(|l| (l.page, l.index)).collect::<Vec<_>>(), files)
        };
        let shown = named(doc);
        assert_eq!((shown.0.len(), shown.1.len()), (1, 2), "{said}");
        Session::refresh(doc).unwrap();
        assert_eq!(shown, named(doc), "{said}");
    };
    check(&mut s, "as opened");
    let note = Shape::Note { at: [300.0, 300.0], icon: NoteIcon::Comment };
    s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape: note, contents: "new".into(), author: "Ann".into(), style: Style::default() }))
        .unwrap();
    assert!(!s.get(id).unwrap().places_stale);
    check(&mut s, "a comment added after them");
    s.apply(id, Edit::DeleteAnnotation { page: 0, index: 0 }).unwrap();
    check(&mut s, "one deleted before them");
    s.undo(id).unwrap();
    check(&mut s, "and brought back");
}
