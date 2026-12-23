//! Walks one PDF through a day's work and checks each step against what should be there:
//! open, change text, comment, reorganise pages, undo and redo, save, reopen, save again, redact, fill in, protect.
//!
//! `cargo run -p halopdf-engine --example acceptance -- in.pdf out-folder [password]`
//!
//! Prints one line per step: step, `ok`, `refused` (the message the user would read) or `FAILED`, milliseconds, details.
//! Nothing is written next to the input. `docs/refactor/tools/acceptance.py` runs it over a folder of files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use halopdf_annot::{Markup, NewAnnotation, NoteIcon, OverlayLook, Shape, Style, rect_quad};
use halopdf_engine::{BlockStyle, DamagedPage, DocId, Edit, EditError, FieldValue, FormFieldKind, PageDamage, Protection, RangeStyle, Session};
use halopdf_render::{PageRenderer, RenderRequest, RequestKind};
use halopdf_testkit::{Ink, letters_ink, letters_lost};

/// Added to a paragraph: Chinese, Latin letters and digits, so a font without them shows up.
const MARK: &str = "验收Check7";

struct Run {
    bytes: Arc<Vec<u8>>,
    password: Option<String>,
    out: PathBuf,
}

/// What a step found: details, a refusal the user would read, or a defect.
enum Outcome {
    Fine(String),
    Refused(String),
    Wrong(String),
}
use Outcome::{Fine, Refused, Wrong};

fn step(name: &str, work: impl FnOnce() -> Outcome) -> bool {
    let began = Instant::now();
    let outcome = work();
    let ms = began.elapsed().as_millis();
    let (state, detail) = match &outcome {
        Fine(d) => ("ok", d),
        Refused(d) => ("refused", d),
        Wrong(d) => ("FAILED", d),
    };
    println!("{name}\t{state}\t{ms}\t{}", detail.replace(['\n', '\t', '\r'], " "));
    matches!(outcome, Fine(_))
}

fn text(s: &Session, id: DocId, page: usize) -> String {
    s.get(id).map(|d| d.text_lines(page).into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

fn page_count(s: &Session, id: DocId) -> usize {
    s.get(id).map_or(0, |d| d.info.pages.len())
}

fn comments(s: &Session, id: DocId) -> usize {
    s.get(id).map_or(0, |d| d.info.annotations.len())
}

/// What the document's signatures are said to be worth, one entry each; empty when it isn't signed.
fn signatures(s: &Session, id: DocId) -> Vec<String> {
    let of = |d: &halopdf_engine::Document| {
        d.signatures.iter().filter(|s| s.signed).map(|s| format!("{} is {:?}, changes since: {:?}", s.field, s.status, s.modification)).collect()
    };
    s.get(id).map(of).unwrap_or_default()
}

/// A signed document whose page text was changed must say so for each signature.
fn changes_told(s: &Session, id: DocId) -> Outcome {
    let now = signatures(s, id);
    let silent = now.iter().any(|s| !s.contains("is Invalid") || !s.contains("Disallowed"));
    if silent { Wrong(format!("a change of the text isn't told: {}", now.join("; "))) } else { Fine(now.join("; ")) }
}

/// Whether a drawn page has nothing on it.
fn flat(px: &[u8]) -> bool {
    px.as_chunks::<4>().0.iter().all(|p| p == &px[..4])
}

/// Whether the user is told that page `page` can't be read at all.
fn told_unreadable(s: &Session, id: DocId, page: usize) -> bool {
    let check = s.get(id).and_then(halopdf_engine::Document::page_check);
    check.is_some_and(|check| check.run().contains(&DamagedPage { page, damage: PageDamage::Whole }))
}

/// How often each visible character occurs: a rewritten paragraph may break its lines elsewhere.
fn letters(t: &str) -> BTreeMap<char, usize> {
    let mut m = BTreeMap::new();
    for c in t.chars().filter(|c| !c.is_whitespace()) {
        *m.entry(c).or_default() += 1;
    }
    m
}

/// Characters missing from and added to `now`.
fn difference(before: &str, now: &str) -> Option<String> {
    let (a, b) = (letters(before), letters(now));
    let less = |x: &BTreeMap<char, usize>, y: &BTreeMap<char, usize>| -> String {
        x.iter().flat_map(|(c, n)| std::iter::repeat_n(*c, n.saturating_sub(y.get(c).copied().unwrap_or(0)))).take(60).collect()
    };
    let (lost, extra) = (less(&a, &b), less(&b, &a));
    (!lost.is_empty() || !extra.is_empty()).then(|| format!("lost “{lost}”, unexpected “{extra}”"))
}

/// The pages looked at: all of a short document, else the first, middle and last ones.
fn sample(n: usize) -> Vec<usize> {
    if n <= 40 { (0..n).collect() } else { vec![0, 1, n / 2, n - 2, n - 1] }
}

fn pixels(s: &Session, id: DocId, page: usize) -> Result<(u32, u32, Vec<u8>), String> {
    let (doc, config) = (s.get(id).ok_or("closed")?, s.render_config(id).ok_or("no renderer")?);
    let out =
        PageRenderer::new(doc.display.clone(), config).render(RenderRequest { page, kind: RequestKind::Pixels, scale: 0.75, ..Default::default() });
    out.error.map_or(Ok((out.width, out.height, out.rgba.to_vec())), |e| Err(format!("{e:?}")))
}

/// How much ink there is where page `page` says its letters are.
fn ink(s: &Session, id: DocId, page: usize) -> Result<Ink, String> {
    /// Pixels to a point: small print has enough of them to tell a letter from none.
    const SCALE: f64 = 2.0;
    let (doc, config) = (s.get(id).ok_or("closed")?, s.render_config(id).ok_or("no renderer")?);
    let mut renderer = PageRenderer::new(doc.display.clone(), config);
    let drawn = renderer.render(RenderRequest { page, scale: SCALE as f32, ..Default::default() });
    let said = renderer.render(RenderRequest { page, scale: 1.0, kind: RequestKind::Text, ..Default::default() });
    if let Some(e) = drawn.error.or(said.error) {
        return Err(e);
    }
    let text = said.text.ok_or("no text")?;
    let letters = text.glyphs.iter().map(|g| (g.text.as_str(), g.rect.map(|v| f64::from(v) * SCALE)));
    Ok(letters_ink(&drawn.rgba, drawn.width as usize, letters))
}

/// Where page `page` is drawn differently from `was`, outside the rectangles `touched` (user space, grown by 4 points).
fn changed_elsewhere(s: &Session, id: DocId, page: usize, was: &(u32, u32, Vec<u8>), touched: &[[f64; 4]]) -> Option<String> {
    let now = match pixels(s, id, page) {
        Ok(now) if (now.0, now.1) == (was.0, was.1) => now,
        Ok(now) => return Some(format!("drawn {} × {} instead of {} × {}", now.0, now.1, was.0, was.1)),
        Err(e) => return Some(e),
    };
    let info = &s.get(id)?.info.pages[page];
    let (mut count, mut around) = (0u32, [f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
    for (i, (a, b)) in was.2.as_chunks::<4>().0.iter().zip(now.2.as_chunks::<4>().0).enumerate() {
        if a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 8) {
            continue;
        }
        let (x, y) = (i as u32 % was.0, i as u32 / was.0);
        let [x, y] = info.view_to_user_f64((f64::from(x) + 0.5) / 0.75, (f64::from(y) + 0.5) / 0.75);
        if touched.iter().any(|r| x > r[0] - 4.0 && x < r[2] + 4.0 && y > r[1] - 4.0 && y < r[3] + 4.0) {
            continue;
        }
        count += 1;
        around = [around[0].min(x), around[1].min(y), around[2].max(x), around[3].max(y)];
    }
    let share = 100.0 * f64::from(count) / f64::from((was.0 * was.1).max(1));
    (count > 20).then(|| format!("{share:.2} % of the page changed outside {touched:.0?}, within {around:.0?}"))
}

impl Run {
    fn open(&self) -> Result<(Session, DocId), String> {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("in.pdf", None, self.bytes.clone(), self.password.as_deref()).map_err(|e| e.to_string())?;
        Ok((s, id))
    }

    /// Save as the application does: check, write, note it as saved. Returns the file's bytes as read back, or
    /// whether the save was refused, with the reason the user would read, or went wrong.
    fn save(&self, s: &mut Session, id: DocId, name: &str) -> Result<Arc<Vec<u8>>, Outcome> {
        let bytes = s.save_bytes(id).map_err(|e| match e {
            EditError::Invalid(why) => Refused(why),
            EditError::MissingPages(why) => Refused(why.to_string()),
            e => Wrong(format!("save: {e}")),
        })?;
        s.check_save(id, &bytes).map_err(|e| Wrong(format!("check before writing: {e}")))?;
        let path = self.out.join(name);
        std::fs::write(&path, bytes.as_slice()).map_err(|e| Wrong(e.to_string()))?;
        s.mark_saved(id, bytes, Some(path.to_string_lossy().into_owned())).map_err(|e| Wrong(format!("after writing: {e}")))?;
        std::fs::read(&path).map(Arc::new).map_err(|e| Wrong(e.to_string()))
    }

    /// The first paragraph with a few letters in it, on the first pages, with its text as the editor shows and submits it.
    fn paragraph(s: &Session, id: DocId) -> Option<(usize, usize, String, [f64; 4])> {
        let doc = s.get(id)?;
        (0..doc.info.pages.len().min(5)).find_map(|p| {
            doc.text_blocks(p)
                .into_iter()
                .enumerate()
                .find(|(_, b)| b.text.chars().filter(|c| c.is_alphabetic()).count() >= 6)
                .map(|(i, b)| (p, i, b.editor_text, b.rect))
        })
    }

    fn day(&self) {
        let mut opened = None;
        step("open", || match self.open() {
            Err(e) => Refused(e),
            Ok((s, id)) => {
                let d = s.get(id).expect("just opened");
                let detail = format!(
                    "{} pages, {} comments, {} fields, signed {}, encrypted {}, editable {}{}, warnings: {}",
                    d.info.pages.len(),
                    d.info.annotations.len(),
                    d.form.len(),
                    d.is_signed(),
                    d.info.encrypted,
                    d.editable(),
                    d.read_only_reason.as_ref().map(|r| format!(" ({r})")).unwrap_or_default(),
                    d.info.warnings.join("; "),
                );
                opened = Some((s, id));
                Fine(detail)
            }
        });
        let Some((mut s, id)) = opened else { return };
        let mut told = Vec::new();
        if let Some(check) = s.get(id).and_then(halopdf_engine::Document::page_check) {
            step("look for damaged pages", || {
                told = check.run();
                if told.is_empty() {
                    return Fine("none".into());
                }
                Fine(format!("told: {}", told.iter().take(20).map(|d| format!("page {} {:?}", d.page + 1, d.damage)).collect::<Vec<_>>().join(", ")))
            });
        }
        let n = page_count(&s, id);
        let pages = sample(n);
        let before: BTreeMap<usize, String> = pages.iter().map(|&p| (p, text(&s, id, p))).collect();
        let comments_before = comments(&s, id);
        let drawn = pages.iter().rev().find(|&&p| p != 0 && p != n - 1).copied();
        let picture = drawn.map(|p| pixels(&s, id, p));
        step("draw", || match pixels(&s, id, 0) {
            Err(e) => Wrong(e),
            Ok((w, h, px)) if flat(&px) => {
                // A page that can't be read is blank. What matters is that the user hears why.
                if told.contains(&DamagedPage { page: 0, damage: PageDamage::Whole }) {
                    return Refused("page 1 looks blank, and the user is told that its content can't be read".into());
                }
                Wrong(format!("page 1 is one flat colour at {w} × {h}"))
            }
            Ok((w, h, _)) => Fine(format!("{w} × {h}")),
        });

        let first_page = pixels(&s, id, 0);
        let signed = signatures(&s, id);
        if !signed.is_empty() {
            step("signatures as opened", || Fine(signed.join("; ")));
        }
        let mut expected = before.clone();
        let mut edited = None;
        step("change text", || {
            let Some((page, block, old, rect)) = Self::paragraph(&s, id) else { return Fine("no text to change (a scan or drawing)".into()) };
            let was = pixels(&s, id, page);
            let new = format!("{old}{MARK}");
            if let Err(e) = s.apply(id, Edit::EditTextBlock { page, block, text: new, style: BlockStyle::default() }) {
                return Refused(e.to_string());
            }
            let notices = s.get(id).map(|d| format!("{:?}", d.edit_notices)).unwrap_or_default();
            let want = format!("{}{MARK}", before[&page]);
            let now = text(&s, id, page);
            expected.insert(page, now.clone());
            edited = Some(page);
            let mut touched = vec![rect];
            touched.extend(
                s.get(id)
                    .into_iter()
                    .flat_map(|d| d.text_blocks(page))
                    .filter(|b| b.text.contains("Check7") || b.text.contains("验收"))
                    .map(|b| b.rect),
            );
            let looks = was.ok().and_then(|was| changed_elsewhere(&s, id, page, &was, &touched));
            let wrong: Vec<String> = difference(&want, &now).into_iter().chain(looks).collect();
            if wrong.is_empty() {
                Fine(format!("page {}, notices {notices}", page + 1))
            } else {
                Wrong(format!("page {}: {}; notices {notices}", page + 1, wrong.join("; ")))
            }
        });

        if !signed.is_empty() && edited.is_some() {
            step("signatures after the text change", || changes_told(&s, id));
        }

        let mut added = 0;
        step("comment", || {
            let rect = Self::paragraph(&s, id).map_or([72.0, 400.0, 300.0, 420.0], |(_, _, _, r)| r);
            let shapes = [
                Shape::TextMarkup { kind: Markup::Highlight, quads: vec![rect_quad(rect)] },
                Shape::Note { at: [rect[0], rect[3]], icon: NoteIcon::Comment },
                Shape::TextBox { rect: [72.0, 72.0, 272.0, 110.0], font_size: 12.0 },
            ];
            for shape in shapes {
                let new = NewAnnotation { page: 0, shape, style: Style::default(), contents: format!("批注 {MARK}"), author: "验收".into() };
                match s.apply(id, Edit::AddAnnotation(new)) {
                    Ok(()) => added += 1,
                    Err(e) => return Refused(e.to_string()),
                }
            }
            let now = comments(&s, id);
            if now == comments_before + added { Fine(format!("{now} comments")) } else { Wrong(format!("{comments_before} + {added} became {now}")) }
        });

        // The order the pages should end in, by their number in the original.
        let mut order: Vec<usize> = (0..n).collect();
        step("reorganise pages", || {
            let mut edits = vec![Edit::RotatePages { pages: vec![0], degrees: 90 }];
            if n > 1 {
                edits.push(Edit::MovePages { pages: vec![n - 1], to: 0 });
            }
            edits.extend([
                Edit::DuplicatePages { pages: vec![0], at: Some(n) },
                Edit::InsertBlankPage { at: 0, width: 595.0, height: 842.0 },
                Edit::DeletePages { pages: vec![0] },
            ]);
            for edit in edits {
                let name = format!("{edit:?}").chars().take(16).collect::<String>();
                if let Err(e) = s.apply(id, edit) {
                    return Refused(format!("{name}: {e}"));
                }
            }
            order.rotate_right(1);
            order.push(order[0]);
            let count = page_count(&s, id);
            if count != order.len() { Wrong(format!("{count} pages instead of {}", order.len())) } else { Fine(format!("{count} pages")) }
        });
        let organised = page_count(&s, id) == order.len() && order.len() == n + 1;
        if !organised {
            order = (0..n).collect();
        }
        let check = |s: &Session, id: DocId| -> Vec<String> {
            let mut wrong = Vec::new();
            for (at, from) in order.iter().enumerate() {
                if let Some(want) = expected.get(from)
                    && let Some(d) = difference(want, &text(s, id, at))
                {
                    wrong.push(format!("page {} (was {}): {d}", at + 1, from + 1));
                }
            }
            wrong
        };

        step("undo and redo everything", || {
            let mut undone = 0;
            while s.undo(id).is_ok() {
                undone += 1;
            }
            let mut wrong: Vec<String> =
                pages.iter().filter_map(|&p| difference(&before[&p], &text(&s, id, p)).map(|d| format!("after undo, page {}: {d}", p + 1))).collect();
            if (page_count(&s, id), comments(&s, id)) != (n, comments_before) {
                wrong.push(format!("after undo: {} pages, {} comments", page_count(&s, id), comments(&s, id)));
            }
            if let Some(d) = first_page.as_ref().ok().and_then(|was| changed_elsewhere(&s, id, 0, was, &[])) {
                wrong.push(format!("after undo, page 1: {d}"));
            }
            if signatures(&s, id) != signed {
                wrong.push(format!("after undo, signatures: {}", signatures(&s, id).join("; ")));
            }
            for _ in 0..undone {
                if let Err(e) = s.redo(id) {
                    wrong.push(format!("redo: {e}"));
                }
            }
            wrong.extend(check(&s, id));
            if wrong.is_empty() { Fine(format!("{undone} steps")) } else { Wrong(wrong.join("; ")) }
        });

        let mut saved = None;
        step("save", || match self.save(&mut s, id, "day.pdf") {
            Err(e) => e,
            Ok(b) => {
                let detail =
                    format!("{} KB, was {} KB, appended to the original: {}", b.len() / 1024, self.bytes.len() / 1024, b.starts_with(&self.bytes));
                saved = Some(b);
                Fine(detail)
            }
        });
        let Some(saved) = saved else { return };
        s.close(id);
        let mut again = Session::new().with_clock(|| 1_700_000_100);
        let mut reopened = None;
        step("reopen", || match again.open("day.pdf", None, saved.clone(), self.password.as_deref()) {
            Err(e) => Wrong(e.to_string()),
            Ok(id) => {
                reopened = Some(id);
                let mut wrong = check(&again, id);
                let (count, now) = (page_count(&again, id), comments(&again, id));
                if count != order.len() {
                    wrong.push(format!("{count} pages instead of {}", order.len()));
                }
                if now < comments_before + added {
                    wrong.push(format!("{now} comments instead of at least {}", comments_before + added));
                }
                if let (Some(p), Some(Ok(was))) = (drawn, &picture)
                    && Some(p) != edited
                    && let Some(at) = order.iter().position(|&o| o == p)
                {
                    match pixels(&again, id, at) {
                        Err(e) => wrong.push(format!("page {}: {e}", at + 1)),
                        Ok(now) if now != *was => wrong.push(format!("page {} (was {}), never edited, is drawn differently", at + 1, p + 1)),
                        Ok(_) => {}
                    }
                }
                if wrong.is_empty() { Fine(format!("{count} pages, {now} comments")) } else { Wrong(wrong.join("; ")) }
            }
        });
        let Some(id) = reopened else { return };
        if !signed.is_empty() && edited.is_some() {
            step("signatures after reopening", || changes_told(&again, id));
        }
        step("save a second time", || {
            if let Err(e) = again.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }) {
                return Refused(e.to_string());
            }
            let bytes = match self.save(&mut again, id, "day-2.pdf") {
                Ok(b) => b,
                Err(e) => return e,
            };
            let mut third = Session::new();
            match third.open("day-2.pdf", None, bytes, self.password.as_deref()) {
                Err(e) => Wrong(e.to_string()),
                Ok(id) => {
                    let wrong = check(&third, id);
                    if wrong.is_empty() { Fine(String::new()) } else { Wrong(wrong.join("; ")) }
                }
            }
        });
    }

    /// Makes a few letters of a paragraph of several rows larger, and looks whether every letter of the page still shows.
    fn restyle(&self) {
        let Ok((mut s, id)) = self.open() else { return };
        step("change format", || {
            let several =
                |b: &halopdf_engine::TextBlock| b.rows.len() > 1 && !b.invisible && b.text.chars().filter(|c| c.is_alphabetic()).count() >= 12;
            let found = (0..page_count(&s, id).min(5)).find_map(|page| {
                let (block, b) = s.get(id)?.text_blocks(page).into_iter().enumerate().find(|(_, b)| several(b))?;
                Some((page, block, b))
            });
            let Some((page, block, b)) = found else { return Fine("no paragraph of several rows (a scan, a drawing or a form)".into()) };
            // Three letters in the middle of its first row.
            let row = b.editor_text.split('\n').next().unwrap_or_default();
            let letters: Vec<(usize, char)> = row.char_indices().filter(|(_, c)| c.is_alphanumeric()).collect();
            let middle = letters.get(letters.len() / 2..).unwrap_or_default();
            let Some(((from, _), (to, last))) = middle.first().zip(middle.iter().take(3).next_back()) else {
                return Fine("the paragraph starts with a row without letters".into());
            };
            let range = *from..to + last.len_utf8();
            let (was, looked) = (ink(&s, id, page), pixels(&s, id, page));
            let style = BlockStyle { ranges: vec![RangeStyle { range, size: Some(b.size * 1.5), ..Default::default() }], ..Default::default() };
            let before = text(&s, id, page);
            if let Err(e) = s.apply(id, Edit::EditTextBlock { page, block, text: b.editor_text.clone(), style }) {
                return Refused(e.to_string());
            }
            let after = s.get(id).map(|d| d.text_blocks(page)).unwrap_or_default();
            // Where the paragraph is now: it may have a row more, or higher ones.
            let over = |r: &[f64; 4]| r[0] < b.rect[2] && r[2] > b.rect[0] && r[1] < b.rect[3] && r[3] > b.rect[1];
            let touched: Vec<[f64; 4]> = after.iter().map(|now| now.rect).filter(over).chain([b.rect]).collect();
            let looks = looked.ok().and_then(|was| changed_elsewhere(&s, id, page, &was, &touched));
            let hidden = match (was, ink(&s, id, page)) {
                (Ok(was), Ok(now)) => {
                    Some(letters_lost(&was, &now)).filter(|lost| !lost.is_empty()).map(|lost| format!("no longer show: {}", lost.concat()))
                }
                (was, now) => was.err().or(now.err()),
            };
            let wrong: Vec<String> = difference(&before, &text(&s, id, page)).into_iter().chain(hidden).chain(looks).collect();
            let what = format!("page {}, {} rows, {} letters", page + 1, b.rows.len(), b.text.chars().count());
            if wrong.is_empty() { Fine(what) } else { Wrong(format!("{what}: {}", wrong.join("; "))) }
        });
    }

    /// The removed words go to `redacted.txt` (out folder), so other programs can look for them.
    fn redact(&self) {
        let Ok((mut s, id)) = self.open() else { return };
        step("redact", || {
            let target = Self::paragraph(&s, id);
            let (page, rect) = target.as_ref().map_or((0, [200.0, 300.0, 400.0, 500.0]), |(p, _, _, r)| (*p, *r));
            let images = |s: &Session, id: DocId| -> Vec<Option<Vec<u8>>> {
                s.get(id).map(|d| (0..d.page_images(page).len()).map(|i| d.page_image_file(page, i).ok().map(|f| f.1)).collect()).unwrap_or_default()
            };
            let (pictures, was) = (images(&s, id), pixels(&s, id, page));
            // Blank only because the page view can't read it, which the user is told of.
            let unread = was.as_ref().is_ok_and(|was| flat(&was.2)) && told_unreadable(&s, id, page);
            let shape = Shape::Redact { quads: vec![rect_quad(rect)], overlay: String::new(), look: OverlayLook::default() };
            let mark = NewAnnotation { page, shape, style: Style::default(), contents: String::new(), author: String::new() };
            // What shows a comment, link or field, and where, to leave out what goes with a removed one.
            let listed = |s: &Session| -> Vec<(String, [f64; 4])> {
                let Some(d) = s.get(id) else { return Vec::new() };
                let comments = d.info.annotations.iter().filter(|a| a.page == page && a.subtype != "Redact");
                let fields = d.form.iter().flat_map(|f| f.widgets.iter().filter(|w| w.page == Some(page)).map(|w| (f.name.clone(), w.rect)));
                comments.map(|a| (a.subtype.clone(), a.rect.map(f64::from))).chain(fields).collect()
            };
            if let Err(e) = s.apply(id, Edit::AddAnnotation(mark)) {
                return Refused(e.to_string());
            }
            let there = listed(&s);
            let told = match s.redaction_losses(id) {
                Ok(told) => told,
                Err(e) => return Refused(e.to_string()),
            };
            if let Err(e) = s.apply(id, Edit::ApplyRedactions { pages: None }) {
                return Refused(e.to_string());
            }
            let still = listed(&s);
            let gone: Vec<[f64; 4]> = there.iter().filter(|a| !still.contains(a)).map(|(_, r)| *r).collect();
            if !gone.is_empty() && told.comments + told.links + told.fields.len() == 0 {
                return Wrong(format!("{} comments, links or fields went without a word", gone.len()));
            }
            let touched: Vec<[f64; 4]> = gone.into_iter().chain([rect]).collect();
            let notices = s.get(id).map(|d| format!("{told:?} {:?}", d.edit_notices)).unwrap_or_default();
            let bytes = match self.save(&mut s, id, "redacted.pdf") {
                Ok(b) => b,
                Err(e) => return e,
            };
            if bytes.starts_with(&self.bytes) {
                return Wrong("the saved file still contains the original file, with what was removed".into());
            }
            let mut again = Session::new();
            let id = match again.open("redacted.pdf", None, bytes, self.password.as_deref()) {
                Ok(id) => id,
                Err(e) => return Wrong(e.to_string()),
            };
            // The file is written anew, and that can mend such a page: what it shows then was always on it.
            let mended = unread && !told_unreadable(&again, id, page);
            let looks = if mended { None } else { was.ok().and_then(|was| changed_elsewhere(&again, id, page, &was, &touched)) };
            let Some((_, _, secret, _)) = target else {
                // Whether a picture lies under the mark is not known here: the reader of the report looks at the drawing.
                let same = if images(&again, id) == pictures { "unchanged" } else { "changed" };
                return looks.map_or_else(|| Fine(format!("{} pictures, {same}, notices {notices}", pictures.len())), Wrong);
            };
            let _ = std::fs::write(self.out.join("redacted.txt"), format!("{}\n{secret}", page + 1));
            let left = text(&again, id, page);
            let words: Vec<&str> = secret.lines().map(str::trim).filter(|l| l.chars().count() >= 4 && left.contains(l)).collect();
            if let Some(d) = looks {
                return Wrong(format!("page {}: {d}; still readable: {}; notices {notices}", page + 1, words.join(" / ")));
            }
            if words.is_empty() {
                Fine(format!("page {}, {} characters removed, notices {notices}", page + 1, secret.chars().count()))
            } else {
                Wrong(format!("still readable: {}", words.join(" / ")))
            }
        });
    }

    fn fill_in(&self) {
        let Ok((mut s, id)) = self.open() else { return };
        let fields: Vec<_> =
            s.get(id).map(|d| d.form.iter().map(|f| (f.name.clone(), f.kind, f.max_len, f.options.clone())).collect()).unwrap_or_default();
        if fields.is_empty() || s.get(id).is_some_and(halopdf_engine::Document::is_signed) {
            return;
        }
        step("fill in the form", || {
            let mut want = Vec::new();
            for (name, kind, max, options) in fields.iter().take(200) {
                let value = match kind {
                    FormFieldKind::Text => FieldValue::Text("张三 Lee 7".chars().take(max.unwrap_or(9)).collect()),
                    FormFieldKind::CheckBox => FieldValue::Check(true),
                    FormFieldKind::Combo if !options.is_empty() => FieldValue::Choice(vec![options[options.len() - 1].0.clone()]),
                    _ => continue,
                };
                if let Err(e) = s.apply(id, Edit::SetFieldValue { name: name.clone(), value }) {
                    return Refused(format!("{name}: {e}"));
                }
                want.push((name.clone(), s.get(id).and_then(|d| d.form.iter().find(|f| f.name == *name).map(|f| f.value.clone()))));
            }
            let bytes = match self.save(&mut s, id, "filled.pdf") {
                Ok(b) => b,
                Err(e) => return e,
            };
            let mut again = Session::new();
            let id = match again.open("filled.pdf", None, bytes, self.password.as_deref()) {
                Ok(id) => id,
                Err(e) => return Wrong(e.to_string()),
            };
            let now = |name: &str| again.get(id).and_then(|d| d.form.iter().find(|f| f.name == name).map(|f| f.value.clone()));
            let wrong: Vec<String> = want
                .iter()
                .filter(|(n, v)| now(n) != *v || v.as_ref().is_none_or(Vec::is_empty))
                .map(|(n, v)| format!("{n}: {v:?} became {:?}", now(n)))
                .collect();
            if wrong.is_empty() { Fine(format!("{} fields", want.len())) } else { Wrong(wrong.join("; ")) }
        });
    }

    fn protect(&self) {
        let Ok((mut s, id)) = self.open() else { return };
        step("protect with a password", || {
            let first = text(&s, id, 0);
            let edit = Edit::Protect(Protection { open_password: Some("开门 open".into()), ..Protection::default() });
            if let Err(e) = s.apply(id, edit) {
                return Refused(e.to_string());
            }
            let bytes = match self.save(&mut s, id, "protected.pdf") {
                Ok(b) => b,
                Err(e) => return e,
            };
            for wrong in [None, Some("nope")] {
                if Session::new().open("protected.pdf", None, bytes.clone(), wrong).is_ok() {
                    return Wrong(format!("opens with the password {wrong:?}"));
                }
            }
            let mut again = Session::new();
            match again.open("protected.pdf", None, bytes, Some("开门 open")) {
                Err(e) => Wrong(e.to_string()),
                Ok(id) => difference(&first, &text(&again, id, 0)).map_or_else(|| Fine(String::new()), Wrong),
            }
        });
    }
}

fn main() -> std::process::ExitCode {
    // As the application does when it starts.
    halopdf_engine::use_installed_fonts();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(input), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: acceptance in.pdf out-folder [password]");
        return std::process::ExitCode::FAILURE;
    };
    let bytes = match std::fs::create_dir_all(Path::new(out)).and_then(|()| std::fs::read(input)) {
        Ok(b) => Arc::new(b),
        Err(e) => {
            eprintln!("{input}: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let run = Run { bytes, password: args.get(2).cloned(), out: PathBuf::from(out) };
    run.day();
    run.redact();
    run.fill_in();
    run.protect();
    run.restyle();
    println!("end\tok\t0\t");
    std::process::ExitCode::SUCCESS
}
