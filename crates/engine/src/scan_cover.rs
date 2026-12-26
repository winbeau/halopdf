//! Text of a scan that can't be redrawn in its picture is typed over it: a box in the paper's colour hides the old letters, and
//! with them whatever else is in that box. So it is done only for a level line that nothing crosses. Any other can be selected,
//! copied and searched, but not typed over: that would take away words of other lines.

use halopdf_edit::{TextBlock, TextLine};
use halopdf_geom::Tilted;
use halopdf_render::PageInfo;

/// The steepest line that counts as level, down to across: letters beside each other on it still look level.
const LEVEL: f64 = 0.015;

/// Why the format of a line that something crosses stays: letters in another format are always typed over the scan.
pub const SCAN_FORMAT_STAYS: &str = "Other text crosses this line of the scan, and in another format it would hide that.";

/// Whether the boxes that hide paragraph `own` of the page `info` hide nothing of the other `lines` of it: it runs level as the
/// page is shown, and none of them reaches into it by more than rows set close do. A copy of its own words is none of them.
pub fn hides_only_itself(info: &PageInfo, own: &TextBlock, lines: &[TextLine]) -> bool {
    let [x, y] = own.frame.mapped(|[x, y]| info.user_to_view_f64(x, y)).along;
    if x <= 0.0 || y.abs() > LEVEL * x {
        return false;
    }
    let words: Vec<&TextLine> = own.lines.iter().filter_map(|i| lines.get(*i)).collect();
    let hidden: Vec<Tilted> = words.iter().map(|line| Tilted::level_up(line.rect)).collect();
    let row = hidden.iter().map(|hidden| hidden.size[1]).fold(f64::INFINITY, f64::min);
    // Some files have a word there twice: in the line, and once more by itself.
    let copied = |line: &TextLine, of: &TextLine| {
        let ([left, bottom, right, top], room) = (of.rect, 0.2 * row);
        let within = line.rect[0] > left - room && line.rect[1] > bottom - room && line.rect[2] < right + room && line.rect[3] < top + room;
        within && of.text.contains(line.text.trim())
    };
    let other = |line: &TextLine| !line.text.trim().is_empty() && !words.iter().any(|word| copied(line, word));
    let others = lines.iter().enumerate().filter(|(i, line)| !own.lines.contains(i) && other(line));
    let ink = |line: &TextLine| {
        let at = line.tilted();
        at.grown(-(0.1 * at.size[0]).min(1.0), -0.35 * at.size[1].min(row))
    };
    !others.map(|(_, line)| ink(line)).any(|ink| hidden.iter().any(|hidden| hidden.overlaps(&ink)))
}

/// Whether paragraph `block` of `page` can be typed over without hiding other text. Text that isn't over a scan hides nothing.
pub(crate) fn may_be_covered(editor: &crate::history::Editor, info: &PageInfo, page: usize, block: usize) -> bool {
    let Ok(blocks) = editor.text_blocks(page) else { return false };
    let Some(own) = blocks.get(block).filter(|own| own.invisible) else { return true };
    halopdf_edit::text_lines(&editor.cos, page).is_ok_and(|lines| hides_only_itself(info, own, &lines))
}

impl crate::Document {
    /// Whether paragraph `block` of `page`, where the scan can't be redrawn with a change of it, is typed over the scan. If not,
    /// such a change is refused: it would hide other text.
    pub fn may_be_typed_over(&self, page: usize, block: usize) -> bool {
        let (Some(editor), Some(info)) = (self.editor.as_ref(), self.info.pages.get(page)) else { return false };
        crate::guard(|| may_be_covered(editor, info, page, block)).unwrap_or(false)
    }
}
