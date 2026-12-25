//! Every way HaloPDF has of writing text into a file writes Chinese whole: what is drawn is drawn with every character, and
//! what is only stored is stored as typed. Each kind of edit is named here, without a wildcard, so a new one does not
//! compile until it says whether it writes text, and one that does has to show how here.

use std::collections::BTreeSet;
use std::sync::Arc;

use halopdf_cos::{Dict, Document, ObjRef, Object};
use halopdf_engine::a11y::TagProperty;
use halopdf_engine::{
    AddedContent, AddedText, BlockStyle, DocId, Edit, FieldProps, FieldValue, HeaderFooter, LinkAction, MarkFile, NewAnnotation, NewField,
    PrinterMarks, Session, Shape, StampKind, Style, Watermark,
};
use halopdf_fonts::pdf::Metrics;

use crate::support::pdf::{build, pages, stream, text};

const TEXT: &str = "合同编号：甲方（张三）2026 年";

/// The ways of writing text, with all of them in `ALL`.
macro_rules! ways {
    ($($way:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        enum Way { $($way),+ }
        const ALL: &[Way] = &[$(Way::$way),+];
    };
}

ways! {
    AddText, ChangeText, EditLine, EditParagraph, ReadScan,
    HeaderFooter, ChangeHeaderFooter, Watermark, PrinterMarks,
    Comment, ChangeComment, Reply, CommentAuthor, ReplaceText, TextBox, Typewriter, Callout, Stamp, PictureStamp, AttachedFile, Measurement,
    Scale, Overlay,
    Field, ScriptedField, NewField, FieldProperties, FieldCopy, Flatten,
    FormData, PasteComments,
    Bookmark, RenameBookmark, ImportBookmarks, PageLabels, Properties, Link, ChangeLink, FoundLinks, Attachment, AttachmentDescription,
    AlternateText, TagText, DocumentScript, FieldScript,
}

/// The ways an edit writes the text it was given.
fn ways(edit: &Edit) -> Vec<Way> {
    match edit {
        Edit::AddText { .. } => vec![Way::AddText],
        Edit::PasteContent { content, .. } | Edit::UpdateContent { content, .. } => match content {
            AddedContent::Text(_) => vec![Way::ChangeText],
            AddedContent::Image(_) => vec![],
        },
        Edit::EditTextLine { .. } => vec![Way::EditLine],
        Edit::EditTextBlock { .. } => vec![Way::EditParagraph],
        Edit::AddOcrText { .. } => vec![Way::ReadScan],
        // What the drawn words are fitted with is tested with the scans they belong to (engine `scan_text`).
        Edit::RedrawScannedText { .. } => vec![],
        Edit::AddHeaderFooter { .. } => vec![Way::HeaderFooter],
        Edit::UpdateHeaderFooter { .. } => vec![Way::ChangeHeaderFooter],
        Edit::AddWatermark { .. } => vec![Way::Watermark],
        Edit::AddPrinterMarks { .. } => vec![Way::PrinterMarks],
        Edit::AddAnnotation(new) => match &new.shape {
            Shape::Note { .. }
            | Shape::TextMarkup { .. }
            | Shape::Rectangle { .. }
            | Shape::Oval { .. }
            | Shape::Line { .. }
            | Shape::FreehandHighlight { .. }
            | Shape::Ink { .. }
            | Shape::Polygon { .. }
            | Shape::PolyLine { .. }
            | Shape::Caret { .. } => vec![Way::Comment],
            Shape::TextBox { .. } => vec![Way::TextBox],
            Shape::Typewriter { .. } => vec![Way::Typewriter],
            Shape::Callout { .. } => vec![Way::Callout],
            Shape::Stamp { .. } => vec![Way::Stamp],
            Shape::CustomStamp { .. } => vec![Way::PictureStamp],
            Shape::Attachment { .. } => vec![Way::AttachedFile],
            Shape::Redact { .. } => vec![Way::Overlay],
            // Outlines and marks, whose text is no longer text (typed signatures are tested below).
            Shape::Mark { .. } | Shape::Signature { .. } | Shape::TypedSignature { .. } => vec![],
        },
        Edit::AddCustomStamp { .. } => vec![Way::PictureStamp],
        Edit::SetAnnotationContents { .. } => vec![Way::ChangeComment],
        Edit::ReplyToAnnotation { .. } => vec![Way::Reply],
        Edit::SetAnnotationInfo { .. } => vec![Way::CommentAuthor],
        Edit::ReplaceText { .. } => vec![Way::ReplaceText],
        Edit::AddMeasurement(_) => vec![Way::Measurement],
        Edit::SetMeasurementScale { .. } => vec![Way::Scale],
        Edit::ApplyRedactions { .. } => vec![Way::Overlay],
        Edit::SetFieldValue { .. } => vec![Way::Field],
        Edit::ApplyScriptChanges { .. } => vec![Way::ScriptedField],
        Edit::AddField { .. } => vec![Way::NewField],
        Edit::SetFieldProps { .. } => vec![Way::FieldProperties],
        Edit::CopyField { .. } => vec![Way::FieldCopy],
        Edit::Flatten { .. } | Edit::FlattenFillSign => vec![Way::Flatten],
        Edit::ImportData { .. } => vec![Way::FormData],
        Edit::PasteComments { .. } => vec![Way::PasteComments],
        Edit::AddBookmark { .. } => vec![Way::Bookmark],
        Edit::RenameBookmark { .. } => vec![Way::RenameBookmark],
        Edit::ImportBookmarks { .. } => vec![Way::ImportBookmarks],
        Edit::NumberPages { .. } => vec![Way::PageLabels],
        Edit::SetInfo { .. } => vec![Way::Properties],
        Edit::AddLink { .. } => vec![Way::Link],
        Edit::SetLink { .. } => vec![Way::ChangeLink],
        Edit::AddLinks { .. } => vec![Way::FoundLinks],
        Edit::AddAttachment { .. } => vec![Way::Attachment],
        Edit::EditAttachmentDescription { .. } => vec![Way::AttachmentDescription],
        Edit::SetAltText { .. } => vec![Way::AlternateText],
        Edit::SetTagProperty { .. } => vec![Way::TagText],
        Edit::SetDocumentScript { .. } => vec![Way::DocumentScript],
        Edit::SetFieldScript { .. } => vec![Way::FieldScript],
        Edit::Batch { edits, .. } => edits.iter().flat_map(ways).collect(),
        // These write no text of the user's, or move, style or remove what is there.
        Edit::RotatePages { .. }
        | Edit::DeletePages { .. }
        | Edit::MovePages { .. }
        | Edit::ReversePages { .. }
        | Edit::InsertBlankPage { .. }
        | Edit::DuplicatePages { .. }
        | Edit::SpawnTemplate { .. }
        | Edit::SetTemplateHidden { .. }
        | Edit::ReplacePages { .. }
        | Edit::SetPageBox { .. }
        | Edit::SetTransition { .. }
        | Edit::InsertPagesFrom { .. }
        | Edit::DeleteBookmark { .. }
        | Edit::MoveBookmark { .. }
        | Edit::SetBookmarkPage { .. }
        | Edit::SetBookmarkColor { .. }
        | Edit::SetBookmarkStyle { .. }
        | Edit::BookmarksFromStructure
        | Edit::BookmarksFromTextStyles { .. }
        | Edit::StampPages { .. }
        | Edit::ShapeStamp { .. }
        | Edit::DeleteAnnotation { .. }
        | Edit::SetAnnotationStatus { .. }
        | Edit::EraseInk { .. }
        | Edit::MarkAnnotation { .. }
        | Edit::LockAnnotation { .. }
        | Edit::MoveAnnotation { .. }
        | Edit::ReshapeAnnotation { .. }
        | Edit::SetAnnotationPopup { .. }
        | Edit::SetMarkupRange { .. }
        | Edit::ResizeAnnotation { .. }
        | Edit::StyleAnnotation { .. }
        | Edit::FillAnnotation { .. }
        | Edit::PartOpacity { .. }
        | Edit::FontSizeAnnotation { .. }
        | Edit::BorderColorAnnotation { .. }
        | Edit::BorderShapeAnnotation { .. }
        | Edit::ResetForm { .. }
        | Edit::SetFieldImage { .. }
        | Edit::SetFieldImageTarget { .. }
        | Edit::DuplicateField { .. }
        | Edit::PasteField { .. }
        | Edit::DeleteField { .. }
        | Edit::DeleteWidget { .. }
        | Edit::SetTabOrder { .. }
        | Edit::SetInitialView(_)
        | Edit::FixHairlines { .. }
        | Edit::DeleteAttachment { .. }
        | Edit::ConvertColours { .. }
        | Edit::AutoTagText
        | Edit::AutoTagFormFields
        | Edit::MoveTag { .. }
        | Edit::MarkDecorative { .. }
        | Edit::MarkTagArtifact { .. }
        | Edit::ConvertPdfA { .. }
        | Edit::RemoveStandardId { .. }
        | Edit::EnhanceScan { .. }
        | Edit::EditPageImage { .. }
        | Edit::MoveObjects { .. }
        | Edit::DeleteObjects { .. }
        | Edit::PaintText { .. }
        | Edit::ClearTextFormat { .. }
        | Edit::MakeRoom { .. }
        | Edit::PrepareText { .. }
        | Edit::RegisterTextFont { .. }
        | Edit::MoveInTabOrder { .. }
        | Edit::SetCalculationOrder { .. }
        | Edit::AddBackground { .. }
        | Edit::RemoveMarks { .. }
        | Edit::AddImage { .. }
        | Edit::DeleteContent { .. }
        | Edit::ReplaceImage { .. }
        | Edit::PasteObjects { .. }
        | Edit::ClearRedactions
        | Edit::DeleteLink { .. }
        | Edit::RemoveLinks { .. }
        | Edit::RemoveHidden { .. }
        | Edit::Sanitize
        | Edit::Protect(_)
        | Edit::RemoveProtection => vec![],
    }
}

/// Where the text is afterwards.
#[derive(PartialEq)]
enum Found {
    /// In what the page shows.
    Drawn,
    /// In a string of the file, whole.
    Stored,
}

/// An open document, and the ways its edits have written.
struct Run {
    session: Session,
    id: DocId,
    used: BTreeSet<Way>,
}

const SQUARE: [f64; 4] = [60.0, 300.0, 460.0, 340.0];

/// A page of a letter's size with a paragraph, a text field, a combo box that takes other text, and a list.
fn fixture() -> Vec<u8> {
    build(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 4 0 R >> >> >> >>"
                .to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 4 0 R >> >> /Annots [6 0 R 7 0 R] >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
            stream("", "BT /F1 14 Tf 60 700 Td (Contract number and the parties to it) Tj ET"),
            b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /F 4 /DA (/Helv 10 Tf 0 g) /Rect [60 600 360 620] /P 3 0 R >>".to_vec(),
            b"<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 393216 /T (city) /F 4 /DA (/Helv 10 Tf 0 g) /Opt [(A)] /Rect [60 560 360 580] /P 3 0 R >>"
                .to_vec(),
        ],
        "",
    )
}

/// A page whose square is tagged as a figure.
fn tagged_figure() -> Vec<u8> {
    build(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 5 0 R /MarkInfo << /Marked true >> >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /StructParents 0 >>".to_vec(),
            stream("", "/Figure << /MCID 0 >> BDC 20 20 60 60 re f EMC"),
            b"<< /Type /StructTreeRoot /K 6 0 R /ParentTree 7 0 R >>".to_vec(),
            b"<< /Type /StructElem /S /Document /P 5 0 R /K 8 0 R >>".to_vec(),
            b"<< /Nums [0 [8 0 R]] >>".to_vec(),
            b"<< /Type /StructElem /S /Figure /P 6 0 R /Pg 3 0 R /K 0 >>".to_vec(),
        ],
        "",
    )
}

impl Run {
    fn new() -> Self {
        let mut session = Session::new();
        let id = session.open("form.pdf", None, Arc::new(fixture()), None).unwrap();
        Run { session, id, used: BTreeSet::new() }
    }

    /// Starts over with a document without a form: only there text is tagged.
    fn plain(&mut self) {
        self.id = self.session.open("plain.pdf", None, Arc::new(pages(1, "")), None).unwrap();
    }

    fn go(&mut self, edit: Edit) {
        self.used.extend(ways(&edit));
        if let Err(e) = self.session.apply(self.id, edit.clone()) {
            panic!("{edit:?}: {e}");
        }
    }

    fn comment(&mut self, shape: Shape, contents: &str) {
        let style = Style::default_for(&shape);
        self.go(Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: contents.into(), author: "A".into() }));
    }

    /// Writes [`TEXT`] in one way.
    fn write(&mut self, way: Way) -> Found {
        let text = TEXT.to_string();
        let added = |text: &str| AddedText { text: text.into(), rect: SQUARE, size: 12.0, ..AddedText::default() };
        let marks = |text: &str| {
            let mut settings = HeaderFooter::default();
            settings.text[1] = text.into();
            settings
        };
        let note = || Shape::Note { at: [100.0, 100.0], icon: Default::default() };
        let field = || "name".to_string();
        match way {
            Way::AddText => self.go(Edit::AddText { page: 0, text: added(TEXT) }),
            Way::ChangeText => {
                self.go(Edit::AddText { page: 0, text: added("before") });
                self.go(Edit::UpdateContent { page: 0, index: 0, content: AddedContent::Text(added(TEXT)) });
            }
            Way::EditLine => self.go(Edit::EditTextLine { page: 0, line: 0, text }),
            Way::EditParagraph => self.go(Edit::EditTextBlock { page: 0, block: 0, text, style: BlockStyle::default() }),
            Way::ReadScan => {
                let word = halopdf_ocr::PlacedWord {
                    text,
                    origin: [60.0, 400.0],
                    across: [200.0, 0.0],
                    up: [0.0, 14.0],
                    confidence: None,
                    source: String::new(),
                };
                self.go(Edit::AddOcrText { page: 0, words: vec![word] });
            }
            Way::HeaderFooter => self.go(Edit::AddHeaderFooter { pages: vec![0], settings: marks(TEXT), replace: false }),
            Way::ChangeHeaderFooter => {
                self.go(Edit::AddHeaderFooter { pages: vec![0], settings: marks("before"), replace: false });
                self.go(Edit::UpdateHeaderFooter { old: marks("before"), pages: vec![0], settings: marks(TEXT) });
            }
            Way::Watermark => {
                let settings = Watermark { text, ..Watermark::default() };
                self.go(Edit::AddWatermark { pages: vec![0], settings, replace: false, file: None });
            }
            Way::PrinterMarks => {
                let settings = PrinterMarks { label: text, ..PrinterMarks::default() };
                self.go(Edit::AddPrinterMarks { pages: vec![0], settings, replace: false });
            }
            Way::Comment => {
                self.comment(note(), TEXT);
                return Found::Stored;
            }
            Way::ChangeComment => {
                self.comment(Shape::TextBox { rect: SQUARE, font_size: 12.0 }, "before");
                let index = self.last_comment();
                self.go(Edit::SetAnnotationContents { page: 0, index, text });
            }
            Way::Reply => {
                self.comment(note(), "first");
                let index = self.last_comment();
                self.go(Edit::ReplyToAnnotation { page: 0, index, text, author: "A".into() });
                return Found::Stored;
            }
            Way::CommentAuthor => {
                self.comment(note(), "first");
                let index = self.last_comment();
                self.go(Edit::SetAnnotationInfo { page: 0, index, author: Some(text.clone()), subject: Some(text), icon: None });
                return Found::Stored;
            }
            Way::ReplaceText => {
                let quads = vec![halopdf_engine::rect_quad([60.0, 698.0, 120.0, 712.0])];
                self.go(Edit::ReplaceText { page: 0, quads, text, author: "A".into(), strike: Style::default(), caret: Style::default() });
                return Found::Stored;
            }
            Way::TextBox => self.comment(Shape::TextBox { rect: SQUARE, font_size: 12.0 }, TEXT),
            Way::Typewriter => self.comment(Shape::Typewriter { rect: SQUARE, font_size: 12.0 }, TEXT),
            Way::Callout => {
                let shape = Shape::Callout {
                    rect: SQUARE,
                    knee: [50.0, 280.0],
                    point: [40.0, 250.0],
                    font_size: 12.0,
                    ending: halopdf_annot::LineEnding::OpenArrow,
                };
                self.comment(shape, TEXT);
            }
            Way::Stamp => self.comment(Shape::Stamp { rect: SQUARE, stamp: StampKind::Approved, by: Some(text), words: Default::default() }, ""),
            Way::PictureStamp => {
                let file = MarkFile { name: "stamp.png".into(), bytes: Arc::new(picture()), page: 0 };
                self.go(Edit::AddCustomStamp {
                    page: 0,
                    rect: [60.0, 300.0, 260.0, 400.0],
                    name: TEXT.into(),
                    file,
                    author: "A".into(),
                    line: Some(text),
                });
            }
            Way::AttachedFile => {
                let shape = Shape::Attachment { at: [100.0, 100.0], icon: Default::default(), file: format!("{TEXT}.txt"), data: b"x".to_vec() };
                self.comment(shape, "");
                return Found::Stored;
            }
            Way::Measurement => {
                self.go(Edit::AddMeasurement(halopdf_engine::measure::NewMeasurement {
                    page: 0,
                    kind: halopdf_engine::measure::Kind::Distance,
                    points: vec![[60.0, 200.0], [460.0, 200.0]],
                    scale: halopdf_engine::measure::Scale::new(0.1, TEXT, 2).unwrap(),
                    style: Style::default(),
                    label: text,
                    author: "A".into(),
                }));
            }
            Way::Scale => {
                let scale = halopdf_engine::measure::Scale::new(0.1, "米", 2).unwrap();
                self.go(Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, 612.0, 792.0], name: text, scale });
                return Found::Stored;
            }
            Way::Overlay => {
                let quads = vec![halopdf_engine::rect_quad([50.0, 690.0, 450.0, 720.0])];
                self.comment(Shape::Redact { quads, overlay: text, look: Default::default() }, "");
                self.go(Edit::ApplyRedactions { pages: None });
            }
            Way::Field => {
                self.go(Edit::SetFieldValue { name: field(), value: FieldValue::Text(text) });
                self.go(Edit::SetFieldValue { name: "city".into(), value: FieldValue::Text("北京".into()) });
                assert!(self.drawn().contains("北京"), "a combo box");
            }
            Way::ScriptedField => {
                let change = halopdf_forms::FieldChange { name: field(), value: Some(vec![text]), ..Default::default() };
                self.go(Edit::ApplyScriptChanges { changes: vec![change] });
            }
            Way::NewField => {
                let kinds = [
                    NewField::Button { caption: text.clone() },
                    NewField::List { options: vec!["一".into(), "二".into()], multi: false },
                    NewField::Combo { options: vec!["三".into()], editable: false },
                ];
                for (i, kind) in kinds.into_iter().enumerate() {
                    let y = 100.0 + 60.0 * i as f64;
                    self.go(Edit::AddField { page: 0, rect: [60.0, y, 360.0, y + 40.0], kind, name: Some(format!("{TEXT}{i}")) });
                }
                assert!(self.drawn().contains("一二"), "the options of a list");
            }
            Way::FieldProperties => {
                let props = FieldProps { tooltip: Some(text.clone()), default_value: Some(Some(text)), ..FieldProps::default() };
                self.go(Edit::SetFieldProps { name: field(), props: Box::new(props) });
                self.go(Edit::ResetForm { names: None });
            }
            Way::FieldCopy => {
                self.go(Edit::CopyField { source: field(), widget: 0, page: 0, rect: [60.0, 100.0, 360.0, 120.0], name: text });
                return Found::Stored;
            }
            Way::Flatten => {
                self.go(Edit::SetFieldValue { name: field(), value: FieldValue::Text(text) });
                self.go(Edit::Flatten { comments: true, fields: true });
            }
            Way::FormData => {
                let xfdf = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xfdf xmlns=\"http://ns.adobe.com/xfdf/\"><fields><field name=\"name\"><value>{TEXT}</value></field></fields></xfdf>"
                );
                self.go(Edit::ImportData { name: "data.xfdf".into(), bytes: Arc::new(xfdf.into_bytes()) });
            }
            Way::PasteComments => {
                let xfdf = format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xfdf xmlns=\"http://ns.adobe.com/xfdf/\"><annots><freetext page=\"0\" rect=\"60,300,460,340\" name=\"n\"><contents>{TEXT}</contents><defaultappearance>/Helv 12 Tf 0 g</defaultappearance></freetext></annots></xfdf>"
                );
                self.go(Edit::PasteComments { xfdf, page: 0, offset: None });
            }
            Way::Bookmark => {
                self.go(Edit::AddBookmark { parent: vec![], index: 0, title: text, page: 0, left: None, top: None });
                return Found::Stored;
            }
            Way::RenameBookmark => {
                self.go(Edit::AddBookmark { parent: vec![], index: 0, title: "before".into(), page: 0, left: None, top: None });
                self.go(Edit::RenameBookmark { path: vec![0], title: text });
                return Found::Stored;
            }
            Way::ImportBookmarks => {
                let node = halopdf_organize::OutlineNode {
                    title: text,
                    page: Some(0),
                    view: None,
                    color: None,
                    italic: false,
                    bold: false,
                    open: false,
                    children: vec![],
                };
                self.go(Edit::ImportBookmarks { parent: vec![], index: 0, bookmarks: vec![node], replace: false });
                return Found::Stored;
            }
            Way::PageLabels => {
                self.go(Edit::NumberPages { from: 0, to: 0, style: halopdf_organize::LabelStyle::Decimal, prefix: text, first: 1 });
                return Found::Stored;
            }
            Way::Properties => {
                self.go(Edit::SetInfo { key: "Title".into(), value: text });
                return Found::Stored;
            }
            Way::Link | Way::ChangeLink | Way::FoundLinks => {
                // An address holds ASCII only: it is written percent-encoded, which `links` reads back.
                let address = "https://example.com/合同?方=甲".to_string();
                match way {
                    Way::Link => {
                        self.go(Edit::AddLink { page: 0, rect: SQUARE, action: LinkAction::Uri(address.clone()), style: Default::default() });
                    }
                    Way::ChangeLink => {
                        let action = LinkAction::Uri("https://example.com/".into());
                        self.go(Edit::AddLink { page: 0, rect: SQUARE, action, style: Default::default() });
                        self.go(Edit::SetLink { page: 0, index: 2, rect: None, action: Some(LinkAction::Uri(address.clone())), style: None });
                    }
                    _ => self.go(Edit::AddLinks { links: vec![(0, vec![SQUARE], address.clone())], style: Default::default() }),
                }
                self.address(&address);
                return Found::Stored;
            }
            Way::Attachment => {
                self.go(Edit::AddAttachment { name: format!("{TEXT}.txt"), bytes: b"x".to_vec(), description: Some(text), mime: None });
                return Found::Stored;
            }
            Way::AttachmentDescription => {
                self.go(Edit::AddAttachment { name: "a.txt".into(), bytes: b"x".to_vec(), description: None, mime: None });
                self.go(Edit::EditAttachmentDescription { key: "a.txt".into(), description: Some(text) });
                return Found::Stored;
            }
            Way::AlternateText => {
                self.id = self.session.open("tagged.pdf", None, Arc::new(tagged_figure()), None).unwrap();
                let figure = self.session.get(self.id).unwrap().figures().first().expect("a figure to describe").obj.num;
                self.go(Edit::SetAltText { figure, alt: Some(text) });
                return Found::Stored;
            }
            Way::TagText => {
                self.plain();
                self.go(Edit::AutoTagText);
                let object = self.session.get(self.id).unwrap().tags().last().expect("a tag").object;
                self.go(Edit::SetTagProperty { object, property: TagProperty::ActualText, value: Some(text) });
                return Found::Stored;
            }
            Way::DocumentScript => {
                self.go(Edit::SetDocumentScript { name: TEXT.into(), script: Some(format!("app.alert(\"{TEXT}\");")) });
                return Found::Stored;
            }
            Way::FieldScript => {
                self.go(Edit::SetFieldScript { name: field(), event: "validate".into(), script: Some(format!("app.alert(\"{TEXT}\");")) });
                return Found::Stored;
            }
        }
        Found::Drawn
    }

    fn last_comment(&self) -> usize {
        self.session.get(self.id).unwrap().info.annotations.last().expect("a comment").index
    }

    fn saved(&self) -> Arc<Vec<u8>> {
        self.session.save_bytes(self.id).unwrap()
    }

    fn drawn(&self) -> String {
        drawn(&Document::open(self.saved()).unwrap())
    }

    /// The document has a link to `address`, percent-encoded or as typed.
    fn address(&self, address: &str) {
        let doc = Document::open(self.saved()).unwrap();
        let uris: Vec<String> = strings(&doc).into_iter().filter(|s| s.starts_with("https://example.com/")).collect();
        let decoded: Vec<String> = uris.iter().map(|uri| percent_decoded(uri)).collect();
        assert!(decoded.iter().any(|uri| uri == address), "{uris:?}");
    }
}

fn percent_decoded(text: &str) -> String {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[at]));
        at += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A small opaque picture.
fn picture() -> Vec<u8> {
    let image = halopdf_engine::image_codecs::Image::from_u8(8, 4, halopdf_engine::image_codecs::ChannelLayout::Rgb, vec![120; 96]).unwrap();
    halopdf_engine::image_codecs::encode(&image, halopdf_engine::image_codecs::Format::Png, &Default::default()).unwrap()
}

/// What the page and the appearances of what is on it show, as their fonts say it reads.
fn drawn(doc: &Document) -> String {
    let page = halopdf_model::pages(doc).swap_remove(0);
    let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
    let mut out = String::new();
    let streams = match &*doc.resolve(page.dict.get(b"Contents").unwrap()) {
        Object::Array(items) => items.clone(),
        _ => vec![page.dict.get(b"Contents").unwrap().clone()],
    };
    let content: Vec<Vec<u8>> = streams.iter().filter_map(|s| decoded(doc, s)).collect();
    show(doc, &content.join(&b'\n'), &resources, &mut out, 0);
    let annots = page.dict.get(b"Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    for annot in annots {
        let look = doc.dict(&annot).and_then(|d| doc.dict(d.get(b"AP")?)).and_then(|ap| ap.get(b"N").cloned());
        if let Some(look) = look {
            show_form(doc, &look, &resources, &mut out, 0);
        }
    }
    out
}

fn decoded(doc: &Document, stream: &Object) -> Option<Vec<u8>> {
    match &*doc.resolve(stream) {
        Object::Stream(s) => s.decoded().ok(),
        _ => None,
    }
}

fn show_form(doc: &Document, form: &Object, outer: &Dict, out: &mut String, depth: usize) {
    let Some(content) = decoded(doc, form) else { return };
    let resources = doc.dict(form).and_then(|d| doc.dict(d.get(b"Resources")?)).unwrap_or_else(|| outer.clone());
    show(doc, &content, &resources, out, depth + 1);
}

fn show(doc: &Document, content: &[u8], resources: &Dict, out: &mut String, depth: usize) {
    assert!(depth < 8);
    let named = |kind: &[u8], name: &[u8]| doc.dict(resources.get(kind)?)?.get(name).cloned();
    let mut font = Metrics::fallback();
    let mut read = |font: &Metrics, o: &Object| out.push_str(&o.as_string().map(|s| font.decode(&s.bytes)).unwrap_or_default());
    let mut forms = Vec::new();
    for op in halopdf_content::parse(content).ops {
        if op.is("Tf") {
            font = Metrics::from_dict(doc, &named(b"Font", op.name(0).unwrap()).and_then(|f| doc.dict(&f)).expect("the font is there"));
        } else if op.is("Tj") {
            read(&font, &op.operands[0]);
        } else if op.is("TJ") {
            op.operands[0].as_array().unwrap().iter().for_each(|o| read(&font, o));
        } else if op.is("Do") {
            forms.extend(named(b"XObject", op.name(0).unwrap()));
        }
    }
    for form in forms {
        show_form(doc, &form, resources, out, depth);
    }
}

/// Every string in the file, and every stream that reads as text.
fn strings(doc: &Document) -> Vec<String> {
    fn walk(o: &Object, out: &mut Vec<String>) {
        match o {
            Object::String(s) => out.push(s.to_text()),
            Object::Array(items) => items.iter().for_each(|o| walk(o, out)),
            Object::Dict(d) => d.iter().for_each(|(_, o)| walk(o, out)),
            Object::Stream(s) => {
                s.dict.iter().for_each(|(_, o)| walk(o, out));
                out.extend(s.decoded().ok().and_then(|b| String::from_utf8(b).ok()));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    doc.scan_objects().for_each(|(_, o)| walk(&o, &mut out));
    out
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Fields and comments whose appearance was drawn with a question mark for a character no font had.
fn undrawn(doc: &Document) -> Vec<ObjRef> {
    doc.scan_objects().filter(|(_, o)| o.as_dict().is_some_and(|d| halopdf_fonts::undrawn_mark(d).is_some())).map(|(r, _)| r).collect()
}

#[test]
fn every_way_of_writing_text_writes_chinese_whole() {
    if !halopdf_fonts::cjk_has('张') {
        eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
        return;
    }
    let mut lost = Vec::new();
    for &way in ALL {
        let mut run = Run::new();
        let found = run.write(way);
        assert!(run.used.contains(&way), "{way:?} is shown by an edit of its own: {:?}", run.used);
        let doc = Document::open(run.saved()).unwrap();
        let shown = drawn(&doc);
        let whole = match found {
            Found::Drawn => squeezed(&shown).contains(&squeezed(TEXT)),
            Found::Stored => matches!(way, Way::Link | Way::ChangeLink | Way::FoundLinks) || strings(&doc).iter().any(|s| s.contains(TEXT)),
        };
        if !whole || shown.contains('?') || !undrawn(&doc).is_empty() {
            lost.push(format!("{way:?}: {shown:?}"));
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// What is on the page itself is also what the reader finds, selects and copies there.
#[test]
fn chinese_on_the_page_is_found_by_the_reader() {
    if !halopdf_fonts::cjk_has('张') {
        return;
    }
    for way in [
        Way::AddText,
        Way::EditLine,
        Way::EditParagraph,
        Way::ReadScan,
        Way::HeaderFooter,
        Way::Watermark,
        Way::PrinterMarks,
        Way::Overlay,
        Way::Flatten,
    ] {
        let mut run = Run::new();
        run.write(way);
        let read = text(&run.saved(), 0);
        assert!(squeezed(&read).contains(&squeezed(TEXT)), "{way:?}: {read}");
    }
    // A text file made into a PDF, and a report on comments.
    let session = Session::new();
    let made = session.create_from_text("合同", &format!("{TEXT}\n第二行")).unwrap();
    assert_eq!(text(&made, 0).lines().map(squeezed).collect::<Vec<_>>(), [squeezed(TEXT), "第二行".to_string()]);
}

/// A typed signature is outlines: each character has its own, or there is no signature.
#[test]
fn a_typed_signature_has_every_character() {
    if !halopdf_fonts::cjk_has('张') {
        return;
    }
    let outlines = |text: &str| match halopdf_engine::typed_signature_shape([100.0, 100.0], text, 32.0, 0) {
        Some(Shape::TypedSignature { contours, .. }) => contours.len(),
        _ => 0,
    };
    assert_eq!(outlines("张三 Li"), outlines("张") + outlines("三") + outlines("Li"));
    assert!(outlines("张") > 0 && outlines("三") > 0);
    assert_eq!(outlines("张\u{fdd0}"), 0, "never one with a character left out");
    assert!(halopdf_engine::typed_signature_graphic("张\u{fdd0}").is_none() && halopdf_engine::typed_signature_graphic("张三").is_some());
}
