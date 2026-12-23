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
                office(OfficePickKind::Word, tl!("Word\nto PDF"), "conv-word-pdf")
                    .full(tl!("Create PDF from Word"))
                    .about(tl!("Makes a PDF of a Word file.")),
                office(OfficePickKind::Excel, tl!("Excel\nto PDF"), "conv-excel-pdf")
                    .full(tl!("Create PDF from Excel"))
                    .about(tl!("Makes a PDF of an Excel file.")),
                office(OfficePickKind::PowerPoint, tl!("PPT\nto PDF"), "conv-ppt-pdf")
                    .full(tl!("Create PDF from PowerPoint"))
                    .about(tl!("Makes a PDF of a PowerPoint file.")),
                Item::run("create.images", tl!("Images\nto PDF"), ("conv-img-pdf", "conv-img-pdf")).full(tl!("Create PDF from images…")),
            ],
        );
        pressed.into_iter().for_each(|action| actions.send(action));
        small(
            ui,
            &[
                Item::run("create.clipboard", tl!("Clipboard to PDF"), ("conv-clip-pdf", "conv-clip-pdf")).full(tl!("Create PDF from clipboard")),
                Item::run("create.multiple", tl!("Several files to PDF"), ("conv-file-pdf", "conv-file-pdf"))
                    .full(tl!("Create PDF from multiple files…")),
                Item::act(RibbonAction::OfficeOptions, tl!("Conversion options"), ("fluent-settings", "fluent-settings"))
                    .full(tl!("Conversion options…"))
                    .about(tl!("Chooses the program that converts Office files and how pictures are stored.")),
            ],
        )
        .into_iter()
        .for_each(|action| actions.send(action));
    });

    airy_group(row, "convert.from_pdf", tl!("Export a PDF"), "conv-pdf-word", |ui| {
        large(
            ui,
            &[
                Item::run("export.docx", tl!("Export\nto Word"), ("conv-pdf-word", "conv-pdf-word")).full(tl!("Export to Word…")),
                Item::run("export.pptx", tl!("Export\nto PPT"), ("conv-pdf-ppt", "conv-pdf-ppt")).full(tl!("Export to PowerPoint…")),
                Item::run("export.image", tl!("Export\nto images"), ("conv-pdf-img", "conv-pdf-img")).full(tl!("Export to image…")),
            ],
        );
        small(
            ui,
            &[
                Item::run("export.html", tl!("Export to HTML"), ("conv-pdf-html", "conv-pdf-html")).full(tl!("Export to HTML…")),
                Item::run("export.text", tl!("Export to text"), ("conv-pdf-text", "conv-pdf-text")).full(tl!("Export to text…")),
                Item::run("export.rtf", tl!("Export to RTF"), ("conv-pdf-rtf", "conv-pdf-rtf")).full(tl!("Export to RTF…")),
                Item::run("standards.pdfa", tl!("Save as PDF/A"), ("conv-pdfa", "conv-pdfa")),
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
