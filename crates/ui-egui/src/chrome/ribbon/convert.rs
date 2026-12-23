//! The Convert tab: other files into PDF, PDF into other files, and scans read and made smaller.

use craft::menu::RibbonRow;
use craft::ui::contract::Outbox;

use super::items::{Item, large, small};
use super::{OfficePickKind, RibbonAction, airy_group};

pub(super) fn convert_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "convert.to_pdf", tl!("Create PDF"), "conv-file-pdf", |ui| {
        let office = |kind, label, icon| Item::act(RibbonAction::PickOffice(kind), label, (icon, icon));
        let pressed = large(
            ui,
            &[
                office(OfficePickKind::Word, "Word", "conv-word-pdf").full(tl!("Create PDF from Word")),
                office(OfficePickKind::Excel, "Excel", "conv-excel-pdf").full(tl!("Create PDF from Excel")),
                office(OfficePickKind::PowerPoint, "PPT", "conv-ppt-pdf").full(tl!("Create PDF from PowerPoint")),
                Item::run("create.images", tl!("Images"), ("conv-img-pdf", "conv-img-pdf")).full(tl!("Create PDF from images…")),
            ],
        );
        pressed.into_iter().for_each(|action| actions.send(action));
        small(
            ui,
            &[
                Item::run("create.clipboard", tl!("Clipboard"), ("conv-clip-pdf", "conv-clip-pdf")).full(tl!("Create PDF from clipboard")),
                Item::run("create.multiple", tl!("Multiple files"), ("conv-file-pdf", "conv-file-pdf")).full(tl!("Create PDF from multiple files…")),
            ],
        );
    });

    airy_group(row, "convert.from_pdf", tl!("Export a PDF"), "conv-pdf-word", |ui| {
        large(
            ui,
            &[
                Item::run("export.docx", "Word", ("conv-pdf-word", "conv-pdf-word")).full(tl!("Export to Word…")),
                Item::run("export.pptx", "PPT", ("conv-pdf-ppt", "conv-pdf-ppt")).full(tl!("Export to PowerPoint…")),
                Item::run("export.image", tl!("Image"), ("conv-pdf-img", "conv-pdf-img")).full(tl!("Export to image…")),
            ],
        );
        small(
            ui,
            &[
                Item::run("export.html", "HTML", ("conv-pdf-html", "conv-pdf-html")).full(tl!("Export to HTML…")),
                Item::run("export.text", tl!("Text"), ("conv-pdf-text", "conv-pdf-text")).full(tl!("Export to text…")),
                Item::run("export.rtf", "RTF", ("conv-pdf-rtf", "conv-pdf-rtf")).full(tl!("Export to RTF…")),
                Item::run("standards.pdfa", "PDF/A", ("conv-pdfa", "conv-pdfa")),
            ],
        );
    });

    airy_group(row, "convert.scan", tl!("Recognize and compress"), "fluent-scan-text-24", |ui| {
        large(
            ui,
            &[
                Item::run("ocr.recognize", tl!("Recognize text"), ("fluent-scan-text", "fluent-scan-text-24")).full(tl!("Recognize text…")),
                Item::run("optimize.reduce", tl!("Compress"), ("conv-compress-pdf", "conv-compress-pdf")).full(tl!("Reduce file size")),
            ],
        );
        small(
            ui,
            &[
                Item::run("ocr.enhance", tl!("Enhance scan"), ("fluent-sparkle", "fluent-sparkle")).full(tl!("Enhance scanned file…")),
                Item::run("optimize.advanced", tl!("Optimize"), ("fluent-settings", "fluent-settings")).full(tl!("Optimize PDF…")),
            ],
        );
    });
}
