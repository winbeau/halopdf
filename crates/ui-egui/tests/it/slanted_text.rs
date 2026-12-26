//! Text that runs along a slant, up the page or upside down is edited as level text is: a click opens it, the caret and the
//! selection go along its letters, its frame moves it and its sides set its width. Words that a watermark lies over are still
//! the words' to click.

use egui::{Key, Modifiers, Pos2, Vec2};
use halopdf_engine::{BlockStyle, TextBlock};
use halopdf_testkit::Pdf;

use super::text_format::{App, CMD, clicks, depth, harness_of, key, selected};

const ANGLES: [f64; 5] = [2.0, 15.0, -35.0, 90.0, 180.0];
const SLANTED: &str = "Along the slant";

/// `text` in letters of `size`, along a line that climbs by `degrees` from (`x`, `y`).
fn along(degrees: f64, [x, y]: [f64; 2], size: f64, text: &str) -> String {
    let (sin, cos) = degrees.to_radians().sin_cos();
    format!("BT /F1 {size} Tf {cos:.6} {sin:.6} {:.6} {cos:.6} {x:.4} {y:.4} Tm ({text}) Tj ET\n", -sin)
}

/// A page of 240 × 240 points that draws `content`, shown turned by `rotate`.
fn page(content: &str, rotate: u16) -> Vec<u8> {
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 240 240] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Rotate {rotate} /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"))
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build()
}

/// A page with [`SLANTED`] around its middle, climbing by `degrees`, and a level row at its foot.
fn slanted(degrees: f64, rotate: u16) -> Vec<u8> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let start = [120.0 - 45.0 * cos, 120.0 - 45.0 * sin];
    page(&(along(degrees, start, 12.0, SLANTED) + &along(0.0, [20.0, 12.0], 10.0, "Level words")), rotate)
}

fn blocks(h: &App) -> Vec<TextBlock> {
    h.state().session.docs()[0].text_blocks(0)
}

fn with(h: &App, word: &str) -> (usize, TextBlock) {
    let blocks = blocks(h);
    let at = blocks.iter().position(|b| b.editor_text.contains(word)).unwrap_or_else(|| panic!("{word}: {blocks:?}"));
    (at, blocks[at].clone())
}

fn open(h: &App) -> Option<String> {
    h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone())
}

fn caret(h: &App) -> usize {
    h.state().views[0].session.line_editor.as_ref().and_then(|ed| ed.selection).expect("a caret").caret
}

/// Where letter `n` of the paragraph that says `word` starts on screen (its end past the last), in the middle of its row, and
/// the way its text goes there, one long.
fn letter(h: &App, word: &str, n: usize) -> (Pos2, Vec2) {
    let (block, own) = with(h, word);
    let draft = h.state().session.docs()[0].text_draft(0, block, &own.editor_text, &BlockStyle::default()).unwrap();
    let row = &draft.rows[0];
    let x = row.cells.get(n).map_or_else(|| row.cells.last().unwrap()[1], |cell| cell[0]);
    let xf = h.state().views[0].page_xform(0).unwrap();
    let on_screen = |x: f64| {
        let [x, y] = draft.frame.point([x, (row.top + row.bottom) / 2.0]);
        xf.norm_to_screen(x as f32 / xf.pw, y as f32 / xf.ph)
    };
    (on_screen(x), (on_screen(x + 10.0) - on_screen(x)).normalized())
}

fn drag(h: &mut App, from: Pos2, to: Pos2) {
    for _ in 0..12 {
        h.step();
    }
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.run_steps(2);
    for part in 1..=5 {
        h.hover_at(from + (to - from) * (part as f32 / 5.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(5);
}

/// The angle on screen of the longest side of each closed outline of four corners, in degrees, clockwise from level.
fn outlines(h: &App) -> Vec<f32> {
    fn walk(shape: &egui::Shape, out: &mut Vec<f32>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|shape| walk(shape, out)),
            egui::Shape::Path(path) if path.closed && path.points.len() == 4 => {
                let sides = [path.points[1] - path.points[0], path.points[2] - path.points[1]];
                let long = if sides[0].length() >= sides[1].length() { sides[0] } else { sides[1] };
                if long.length() > 20.0 {
                    out.push(long.angle().to_degrees());
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// The lines of two ends that are drawn: a caret is one, from the top of its row to the bottom.
fn lines(h: &App) -> Vec<[Pos2; 2]> {
    fn walk(shape: &egui::Shape, out: &mut Vec<[Pos2; 2]>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|shape| walk(shape, out)),
            egui::Shape::LineSegment { points, .. } => out.push(*points),
            egui::Shape::Path(path) if !path.closed && path.points.len() == 2 => out.push([path.points[0], path.points[1]]),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// The file `bytes` with Edit text on and all of its page in view.
fn whole_page(bytes: Vec<u8>) -> App {
    let mut h = harness_of(bytes);
    let ctx = h.ctx.clone();
    h.state_mut().set_option(&ctx, "zoom", "200").unwrap();
    h.run_steps(5);
    let view = &h.state().views[0];
    let (area, page) = (view.viewport_rect(), view.page_screen_rect(0).unwrap());
    assert!(area.shrink(12.0).contains_rect(page), "a press at the edge of the area is for what lies there: {page:?} in {area:?}");
    h
}

fn typed(h: &mut App, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(4);
}

#[test]
fn slanted_text_is_clicked_typed_in_and_undone() {
    for (degrees, rotate) in ANGLES.iter().flat_map(|angle| [(*angle, 0), (*angle, 90)]) {
        for zoom in ["50", "100", "330"] {
            let case = format!("{degrees} degrees, page turned {rotate}, {zoom}%");
            let mut h = harness_of(slanted(degrees, rotate));
            let ctx = h.ctx.clone();
            h.state_mut().set_option(&ctx, "zoom", zoom).unwrap();
            h.run_steps(5);
            let (at, way) = letter(&h, "slant", 6);
            clicks(&mut h, at, 1);
            assert_eq!((open(&h).as_deref(), caret(&h)), (Some(SLANTED), 6), "{case}");
            // Its frame runs the way its letters do.
            let turn = way.angle().to_degrees();
            let along = |found: &f32| ((found - turn + 90.0).rem_euclid(180.0) - 90.0).abs() < 1.0;
            assert!(outlines(&h).iter().any(along), "{case}: {:?} for {turn}", outlines(&h));
            // The caret stands across them, where the letter starts, and an input method shows its words there.
            let across = |[top, bottom]: &[Pos2; 2]| {
                let (long, middle) = (*bottom - *top, *top + (*bottom - *top) / 2.0);
                long.length() > 4.0
                    && (long.normalized() - way.rot90()).length().min((long.normalized() + way.rot90()).length()) < 0.02
                    && middle.distance(at) < 0.3 * long.length() + 1.0
            };
            assert!(lines(&h).iter().any(across), "{case}: {:?} at {at:?}", lines(&h));
            let ime = h.output().platform_output.ime.as_ref().expect("the text takes an input method").cursor_rect;
            assert!(ime.expand(3.0).contains(at), "{case}: {ime:?} for {at:?}");
            typed(&mut h, "side ");
            assert_eq!((open(&h).as_deref(), caret(&h)), (Some("Along side the slant"), 11), "{case}");
            key(&mut h, CMD, Key::Enter);
            let (_, now) = with(&h, "slant");
            assert_eq!((now.editor_text.as_str(), depth(&h)), ("Along side the slant", 1), "{case}");
            let climbs = now.frame.along[1].atan2(now.frame.along[0]).to_degrees();
            assert!((climbs - degrees).rem_euclid(360.0).min((degrees - climbs).rem_euclid(360.0)) < 0.1, "{case}: {climbs}");
            h.state_mut().undo(&ctx);
            h.run_steps(3);
            assert_eq!((with(&h, "slant").1.editor_text.as_str(), depth(&h)), (SLANTED, 0), "{case}: one step takes it back");
        }
    }
}

#[test]
fn slanted_text_is_selected_with_the_pointer_and_the_keys() {
    for (degrees, rotate) in ANGLES.iter().flat_map(|angle| [(*angle, 0), (*angle, 90)]) {
        let case = format!("{degrees} degrees, page turned {rotate}");
        let mut h = whole_page(slanted(degrees, rotate));
        let ([from, to], before) = ([6, 9].map(|n| letter(&h, "slant", n).0), blocks(&h));
        drag(&mut h, from, to);
        assert_eq!(selected(&h), "the", "{case}: a drag over closed text");
        let [from, to] = [15, 10].map(|n| letter(&h, "slant", n).0);
        drag(&mut h, from, to);
        assert_eq!(selected(&h), "slant", "{case}: and back, in open text");
        assert_eq!((blocks(&h), depth(&h)), (before, 0), "{case}: nothing moved");
        let ((a, _), (b, _)) = (letter(&h, "slant", 7), letter(&h, "slant", 8));
        clicks(&mut h, a + (b - a) / 2.0, 2);
        assert_eq!(selected(&h), "the", "{case}: two clicks take a word");
        clicks(&mut h, a, 1);
        for _ in 0..2 {
            key(&mut h, Modifiers::SHIFT, Key::ArrowRight);
        }
        assert_eq!(selected(&h), "he", "{case}");
        key(&mut h, Modifiers { alt: true, shift: true, ..Modifiers::NONE }, Key::ArrowRight);
        assert_eq!(selected(&h), "he slant", "{case}: on by a word");
        // What is typed goes in the place of what is selected, and keeps to the letters.
        clicks(&mut h, a, 2);
        typed(&mut h, "a");
        assert_eq!(open(&h).as_deref(), Some("Along a slant"), "{case}");
    }
}

/// A press in the upright box round slanted text, but beside the text itself, isn't for it.
#[test]
fn a_press_beside_slanted_text_is_not_for_it() {
    let mut h = whole_page(slanted(-35.0, 0));
    let (from, _) = letter(&h, "slant", 0);
    let (to, _) = letter(&h, "slant", 15);
    let corner = Pos2::new(from.x.max(to.x) - 8.0, from.y.min(to.y) + 8.0);
    clicks(&mut h, corner, 1);
    assert_eq!(open(&h), None);
    // Nor is it once the text is open: it is applied, as with a click beside level text.
    let (at, _) = letter(&h, "slant", 6);
    clicks(&mut h, at, 1);
    typed(&mut h, "side ");
    clicks(&mut h, corner, 1);
    assert_eq!((open(&h), with(&h, "slant").1.editor_text.as_str()), (None, "Along side the slant"));
}

/// Where a watermark lies over the words of a page a click is for the words, and the watermark is there to click where it is
/// alone.
#[test]
fn a_watermark_leaves_the_words_under_it_to_be_clicked() {
    let words = along(0.0, [20.0, 130.0], 10.0, "Words that a watermark lies over") + &along(0.0, [20.0, 110.0], 10.0, "and more of them below it");
    for [first, then] in [[true, false], [false, true]] {
        let mark = along(35.0, [40.0, 50.0], 28.0, "WATERMARK");
        let drawn = [first.then(|| mark.clone()), Some(words.clone()), then.then_some(mark)].into_iter().flatten().collect::<String>();
        let mut h = whole_page(page(&drawn, 0));
        assert!(blocks(&h).iter().any(|b| b.editor_text == "WATERMARK"), "{:?}", blocks(&h));
        // Every letter of the words, also those in the watermark's frame.
        for (word, n) in [("lies", 2), ("lies", 9), ("lies", 14), ("lies", 20), ("below", 4), ("below", 11), ("below", 17)] {
            let (at, _) = letter(&h, word, n);
            clicks(&mut h, at, 1);
            assert!(open(&h).is_some_and(|text| text.contains(word)), "letter {n} of {word:?}: {:?}", open(&h));
        }
        for n in [1, 8] {
            let (at, _) = letter(&h, "WATERMARK", n);
            clicks(&mut h, at, 1);
            assert_eq!(open(&h).as_deref(), Some("WATERMARK"), "letter {n}");
        }
        // With the watermark open, the words in its frame are still theirs.
        let (at, _) = letter(&h, "lies", 14);
        clicks(&mut h, at, 1);
        assert!(open(&h).is_some_and(|text| text.contains("lies")), "{:?}", open(&h));
    }
}

/// A watermark that ends beside the first letter of a row, or begins beside its last, leaves the letter to the row, also when the
/// pointer comes to it from elsewhere: its side, which reaches out over the letter, takes no press there.
#[test]
fn a_watermarks_end_leaves_the_letter_beside_it_to_its_row() {
    let row = along(0.0, [100.0, 130.0], 10.0, "Words of a row");
    // Where the watermark starts, so that it ends at the first letter or begins at the last.
    for (start, n) in [([69.9, 107.3], 0), ([166.0, 134.0], 13)] {
        for mark_first in [true, false] {
            let mark = along(35.0, start, 14.0, "MARK");
            let mut h = whole_page(page(&if mark_first { mark + &row } else { row.clone() + &mark }, 0));
            let ((from, way), (to, _)) = (letter(&h, "Words", n), letter(&h, "Words", n + 1));
            let at = from + (to - from) / 2.0;
            let (_, frame) = with(&h, "MARK");
            let xf = h.state().views[0].page_xform(0).unwrap();
            let on_page = xf.screen_to_view(at);
            let [along, _] = frame.frame.own([f64::from(on_page.0), 240.0 - f64::from(on_page.1)]);
            let past = (along - frame.frame.size[0]).max(-along);
            assert!((1.5..5.0).contains(&past), "letter {n} is beside the watermark, within the reach of its side: {past} {way:?}");
            clicks(&mut h, at, 1);
            assert!(open(&h).is_some_and(|text| text.contains("Words")), "letter {n}: {:?}", open(&h));
            // The watermark is still there to click.
            let (at, _) = letter(&h, "MARK", 2);
            clicks(&mut h, at, 1);
            assert_eq!(open(&h).as_deref(), Some("MARK"));
        }
    }
}

/// The room of a row's last full stop goes on past its ink, and a press there is the row's, also where a watermark runs over it.
/// Further from the row's ends the watermark has it. The text is unseen, as what is read from a scan: that has no frame to press.
#[test]
fn just_past_the_ends_of_a_row_a_press_is_still_the_rows() {
    let mark = along(35.0, [40.0, 50.0], 28.0, "WATERMARK");
    let unseen = |a: &str, b: &str| format!("3 Tr\n{a}{b}");
    // The row ends, or begins, on the watermark.
    for (x, n, way) in [(60.0, 14, 1.0), (120.0, 0, -1.0)] {
        let row = along(0.0, [x, 125.0], 10.0, "Words of a row");
        for mark_first in [true, false] {
            let mut h = whole_page(page(&if mark_first { unseen(&mark, &row) } else { unseen(&row, &mark) }, 0));
            let (end, _) = letter(&h, "Words", n);
            for (away, says) in [(3.5, "Words of a row"), (16.0, "WATERMARK")] {
                let at = end + Vec2::new(way * away, 0.0);
                let xf = h.state().views[0].page_xform(0).unwrap();
                let (x, y) = xf.screen_to_view(at);
                assert!(with(&h, "WATERMARK").1.frame.contains([f64::from(x), 240.0 - f64::from(y)]), "the watermark is there, too");
                clicks(&mut h, at, 1);
                assert_eq!(open(&h).as_deref(), Some(says), "{away} past letter {n}");
            }
        }
    }
}

/// A drag of its frame takes slanted text where the pointer goes, and one of its side makes its rows as wide.
#[test]
fn slanted_text_is_moved_by_its_frame_and_rewrapped_by_its_side() {
    for degrees in ANGLES {
        let mut h = whole_page(slanted(degrees, 0));
        let scale = h.state().views[0].page_screen_rect(0).unwrap().width() / 240.0;
        let ((at, way), was) = (letter(&h, "slant", 5), with(&h, "slant").1.frame);
        // Above its letters, as they stand.
        let frame = at + way.rot90() * (was.size[1] as f32 * scale / 2.0 + 5.0);
        drag(&mut h, frame, frame + egui::vec2(18.0, -12.0));
        let now = with(&h, "slant").1.frame;
        let by = [18.0, 12.0].map(|v| f64::from(v / scale));
        assert!((0..2).all(|i| (now.origin[i] - was.origin[i] - by[i]).abs() < 0.1), "{degrees}: {was:?} went to {now:?}");
        assert_eq!((open(&h), now.along), (None, was.along), "{degrees}");

        let mut h = whole_page(slanted(degrees, 0));
        let (end, way) = letter(&h, "slant", 15);
        let side = end + way * 4.0;
        drag(&mut h, side, side - way * (30.0 * scale));
        let (_, now) = with(&h, "slant");
        assert_eq!(now.rows.len(), 2, "{degrees}: {:?}", now.editor_text);
        assert!((0..2).all(|i| (now.frame.origin[i] - was.origin[i]).abs() < 0.1), "{degrees}: it starts where it did");
        assert_eq!(depth(&h), 1, "{degrees}");
    }
}

/// The room between two rows of a paragraph isn't its text: a letter of a watermark that can be seen there opens the watermark,
/// also while the paragraph is open. On the letters of a row it is the row that opens.
#[test]
fn a_press_between_two_rows_on_a_watermarks_letter_opens_the_watermark() {
    let rows = ["The committee met on Monday to", "read the report of the year and", "decided to read it once again", "on the day after."];
    let mut content: String = rows.iter().zip([170, 146, 122, 98]).map(|(row, y)| along(0.0, [20.0, f64::from(y)], 12.0, row)).collect();
    content += &along(35.0, [60.0, 70.0], 40.0, "SAMPLE");
    let mut h = whole_page(page(&content, 0));
    let (_, body) = with(&h, "committee");
    assert_eq!(body.rows.len(), 4, "one paragraph: {:?}", body.editor_text);
    let (_, mark) = with(&h, "SAMPLE");
    let on_screen = |h: &App, [x, y]: [f64; 2]| {
        let xf = h.state().views[0].page_xform(0).unwrap();
        xf.norm_to_screen(x as f32 / xf.pw, (240.0 - y) as f32 / xf.ph)
    };
    let lines = h.state().session.docs()[0].text_lines(0);
    // Along the middle of the watermark, where it crosses the rows and the room between them.
    let (mut between, mut on) = (Vec::new(), Vec::new());
    for part in 1..40 {
        let at = mark.frame.point([mark.frame.size[0] * f64::from(part) / 40.0, 0.5 * mark.frame.size[1]]);
        let over = |grown: f64| {
            let own = body.lines.iter().map(|i| lines[*i].rect);
            own.into_iter().any(|r| r[0] < at[0] && at[0] < r[2] && r[1] - grown < at[1] && at[1] < r[3] + grown)
        };
        let inside = body.rect[0] < at[0] && at[0] < body.rect[2] && body.rect[1] < at[1] && at[1] < body.rect[3];
        if over(-1.0) {
            on.push(at);
        } else if inside && !over(1.0) {
            between.push(at);
        }
    }
    assert!(between.len() > 2 && on.len() > 2, "{between:?} {on:?}");
    for (at, says) in [(between[0], "SAMPLE"), (on[0], "committee"), (between[1], "SAMPLE"), (on[1], "committee")] {
        let at = on_screen(&h, at);
        clicks(&mut h, at, 1);
        h.run_steps(20);
        let opened = open(&h).unwrap_or_default();
        assert!(opened.contains(says), "{at:?}: {opened:?} opened, not {says}");
    }
}

/// The outlines at rest don't cross each other: a mark that lies over the words of the page, or is there again and again, has its
/// own only under the pointer. Slanted text that is alone keeps it.
#[test]
fn a_watermarks_marks_are_outlined_under_the_pointer_only() {
    let slants = |h: &App| outlines(h).into_iter().filter(|angle| (angle.rem_euclid(90.0) - 45.0).abs() < 40.0).count();
    let rest = |h: &mut App| {
        h.event(egui::Event::PointerGone);
        h.run_steps(4);
    };
    let row = along(0.0, [20.0, 120.0], 12.0, "The committee met on Monday");
    let mark = |x: f64, y: f64| along(35.0, [x, y], 12.0, "SAMPLE");
    for (case, content, shown) in [
        ("alone", row.clone() + &mark(30.0, 150.0), 1),
        ("over the row", row.clone() + &mark(60.0, 95.0), 0),
        ("again and again", row.clone() + &mark(30.0, 150.0) + &mark(120.0, 150.0) + &mark(30.0, 30.0), 0),
    ] {
        let mut h = whole_page(page(&content, 0));
        rest(&mut h);
        assert_eq!(slants(&h), shown, "{case}");
        // Its first letter, which is beside the row.
        let (at, _) = letter(&h, "SAMPLE", 1);
        h.hover_at(at);
        h.run_steps(4);
        assert!(slants(&h) > shown, "{case}: under the pointer");
    }
}

/// Typed in at once, before the page without it is drawn, slanted text leaves the page as it was for that moment: a cover would lie
/// over the words that it crosses.
#[test]
fn slanted_text_is_never_covered_while_it_is_typed_in() {
    fn filled(shape: &egui::Shape) -> usize {
        match shape {
            egui::Shape::Vec(all) => all.iter().map(filled).sum(),
            egui::Shape::Path(path) => usize::from(path.closed && path.points.len() == 4 && path.fill.a() == 255),
            _ => 0,
        }
    }
    let content = along(0.0, [20.0, 120.0], 12.0, "The committee met on Monday") + &along(35.0, [60.0, 95.0], 12.0, "SAMPLE");
    let mut h = whole_page(page(&content, 0));
    let area = h.state().views[0].page_screen_rect(0).unwrap();
    let covers = |h: &App| {
        let on_page = h.output().shapes.iter().filter(|clipped| area.expand(1.0).contains_rect(clipped.clip_rect));
        on_page.map(|clipped| filled(&clipped.shape)).sum::<usize>()
    };
    // Where the watermark is alone: its end lies on a letter of the row, which is the row's to click.
    let (at, _) = letter(&h, "SAMPLE", 1);
    clicks(&mut h, at, 1);
    key(&mut h, Modifiers::NONE, Key::End);
    assert_eq!((open(&h).as_deref(), caret(&h)), (Some("SAMPLE"), 6));
    for text in ["a", "b", "c"] {
        h.event(egui::Event::Text(text.into()));
        for _ in 0..4 {
            h.step();
            assert_eq!(covers(&h), 0, "after {text}");
        }
    }
    assert_eq!(open(&h).as_deref(), Some("SAMPLEabc"));
}
