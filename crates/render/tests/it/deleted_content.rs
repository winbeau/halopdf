//! What an update deletes from a file is not drawn. The old bytes stay in the file, and the table of
//! the revision before still says where they are.

use std::sync::Arc;

use halopdf_cos::{Document, ObjRef, Object};
use halopdf_render::{RenderConfig, RenderPool, RenderRequest};

const BLACK: &str = "20 200 60 60 re f";
const RED: &str = "1 0 0 rg 100 60 60 60 re f";

fn stream(data: &str) -> String {
    format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len())
}

/// One page with the `/Contents` given; object 4 draws a black box and 5 a red one.
fn base(contents: &str) -> Vec<u8> {
    let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents {contents} >>");
    let bodies =
        ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(), page, stream(BLACK), stream(RED)];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut rows = "0000000000 65535 f \n".to_string();
    for (i, body) in bodies.iter().enumerate() {
        rows.push_str(&format!("{:010} 00000 n \n", out.len()));
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    table(out, &format!("0 6\n{rows}"), "")
}

/// `out` with a table of the subsections `rows` at its end.
fn table(mut out: Vec<u8>, rows: &str, trailer: &str) -> Vec<u8> {
    let at = out.len();
    out.extend_from_slice(format!("xref\n{rows}trailer\n<< /Size 9 /Root 1 0 R {trailer} >>\nstartxref\n{at}\n%%EOF\n").as_bytes());
    out
}

/// Where the newest section of `file` is.
fn newest(file: &[u8]) -> usize {
    let at = file.windows(9).rposition(|w| w == b"startxref").unwrap() + 10;
    std::str::from_utf8(&file[at..]).unwrap().split('\n').next().unwrap().parse().unwrap()
}

/// `file` with an update whose table has the subsections `rows`.
fn updated(file: Vec<u8>, rows: &str) -> Vec<u8> {
    let prev = newest(&file);
    table(file, rows, &format!("/Prev {prev}"))
}

const FREE: &str = "0000000000 00001 f \n";

/// `file` with an update whose cross-reference stream frees object 5.
fn updated_by_a_stream(mut file: Vec<u8>) -> Vec<u8> {
    let (prev, at) = (newest(&file), file.len());
    let data = [0u8, 0, 0, 0, 1, 1, 0, (at >> 8) as u8, at as u8, 0];
    file.extend_from_slice(
        format!("6 0 obj\n<< /Type /XRef /W [1 3 1] /Index [5 2] /Size 9 /Root 1 0 R /Prev {prev} /Length {} >>\nstream\n", data.len()).as_bytes(),
    );
    file.extend_from_slice(&data);
    file.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    file
}

/// How many pixels of page 1 are black and how many red, as the window draws it.
fn boxes(file: &[u8]) -> (usize, usize) {
    let pool = RenderPool::new(Arc::new(file.to_vec()), 1, RenderConfig::default());
    pool.set_queue(vec![RenderRequest { page: 0, scale: 1.0, ..Default::default() }]);
    let start = std::time::Instant::now();
    let page = loop {
        if let Some(page) = pool.try_recv() {
            break page;
        }
        assert!(start.elapsed().as_secs() < 30, "the page is drawn");
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert!(page.error.is_none(), "{:?}", page.error);
    let pixels = page.rgba.to_vec();
    let count = |is: fn(&[u8; 4]) -> bool| pixels.as_chunks::<4>().0.iter().filter(|p| is(p)).count();
    (count(|p| p[..3] == [0, 0, 0]), count(|p| p[..3] == [255, 0, 0]))
}

/// Whether the document model reads object 5 as there.
fn there(file: &[u8]) -> bool {
    *Document::open(Arc::new(file.to_vec())).unwrap().get(ObjRef::new(5, 0)) != Object::Null
}

const BOX: usize = 3600;

#[test]
fn content_deleted_by_an_update_is_not_drawn() {
    for (contents, black) in [("[4 0 R 5 0 R]", BOX), ("5 0 R", 0)] {
        let file = base(contents);
        assert_eq!((boxes(&file), there(&file)), ((black, BOX), true), "{contents}: before");
        let later = |file: Vec<u8>| updated(file, "0 1\n0000000000 65535 f \n");
        for (what, file) in [
            ("a table", updated(file.clone(), &format!("5 1\n{FREE}"))),
            ("a stream", updated_by_a_stream(file.clone())),
            ("an older update", later(updated(file.clone(), &format!("5 1\n{FREE}")))),
            ("an older update by a stream", later(updated_by_a_stream(file.clone()))),
        ] {
            assert_eq!((boxes(&file), there(&file)), ((black, 0), false), "{contents}: freed by {what}");
        }
    }
}

/// What only looks like a deletion, or was taken back, is drawn as before.
#[test]
fn content_that_is_not_deleted_is_drawn() {
    let file = base("[4 0 R 5 0 R]");
    let red = file.windows(8).position(|w| w == b"5 0 obj\n").unwrap();
    // Freed, and in use again in a later update, under the same number.
    let again = updated(updated(file.clone(), &format!("5 1\n{FREE}")), &format!("5 1\n{red:010} 00000 n \n"));
    // Another object freed, and only the head of the list of free numbers.
    let other = updated(file.clone(), &format!("0 1\n0000000000 65535 f \n8 1\n{FREE}"));
    // A subsection that says it starts at 1 and begins with the entry of object 0.
    let shifted =
        updated(file.clone(), &format!("1 2\n0000000000 65535 f \n{:010} 00000 n \n", file.windows(8).position(|w| w == b"1 0 obj\n").unwrap()));
    for (what, file) in [("in use again", again), ("another object", other), ("numbered one too high", shifted)] {
        assert_eq!((boxes(&file), there(&file)), ((BOX, BOX), true), "{what}");
    }
}

/// A hybrid file's table calls free what its stream holds, for readers that don't know of the
/// stream (ISO 32000-2 §7.5.8.4). That is no deletion.
#[test]
fn what_the_stream_of_a_hybrid_update_holds_is_drawn() {
    let mut file = base("[4 0 R 5 0 R]");
    let prev = newest(&file);
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 5 0 R >>";
    let packed = file.len();
    file.extend_from_slice(
        format!("7 0 obj\n<< /Type /ObjStm /N 1 /First 4 /Length {} >>\nstream\n3 0 {page}\nendstream\nendobj\n", page.len() + 4).as_bytes(),
    );
    let at = file.len();
    let data = [2u8, 0, 0, 7, 0, 1, 0, (packed >> 8) as u8, packed as u8, 0];
    file.extend_from_slice(
        format!("8 0 obj\n<< /Type /XRef /W [1 3 1] /Index [3 1 7 1] /Size 9 /Root 1 0 R /Length {} >>\nstream\n", data.len()).as_bytes(),
    );
    file.extend_from_slice(&data);
    file.extend_from_slice(b"\nendstream\nendobj\n");
    let file = table(file, &format!("3 1\n{FREE}"), &format!("/Prev {prev} /XRefStm {at}"));
    assert_eq!((boxes(&file), there(&file)), ((0, BOX), true), "the page as the update has it");
}

/// An object that no revision ever said was in use is no deleted one. The document model reads it as
/// missing and tells of the damage, and the page view doesn't draw it either.
#[test]
fn an_object_called_free_from_the_start_is_not_drawn_either() {
    let mut file = base("[4 0 R 5 0 R]");
    let row = newest(&file) + "xref\n0 6\n".len() + 5 * 20;
    file[row..row + 18].copy_from_slice(b"0000000000 00001 f");
    assert_eq!((boxes(&file), there(&file)), ((BOX, 0), false));
    assert!(Document::open(Arc::new(file)).unwrap().holds_freed_object(5));
}
