//! A bookmark that points at a place on a page, on pages upright and turned.

use halopdf_engine::{Edit, Session};
use halopdf_render::DestView;

/// A bookmark added at a displayed position reads back as the same displayed position on any page
/// rotation: the page's own conversion into user space (`xyz_for_view`) and the inverse one that
/// places the destination on the displayed page (`dest_fraction`). A coordinate not given stays
/// unspecified, and no position at all is the page top.
#[test]
fn a_bookmark_added_at_a_position_reads_back_the_same_position_on_any_page_rotation() {
    let mut s = Session::new();
    let bytes = s.create_blank(300.0, 400.0, 4).unwrap();
    let id = s.open("a.pdf", None, bytes, None).unwrap();
    for (page, degrees) in [(1, 90), (2, 180), (3, 270)] {
        s.apply(id, Edit::RotatePages { pages: vec![page], degrees }).unwrap();
    }
    let near = |got: Option<f32>, want: Option<f32>, what: &str| match (got, want) {
        (Some(g), Some(w)) => assert!((g - w).abs() < 0.05, "{what}: {g} vs {w}"),
        (None, None) => {}
        other => panic!("{what}: {other:?}"),
    };
    for page in 0..4 {
        let info = s.get(id).unwrap().info.pages[page].clone();
        // The displayed size of the page: a quarter turn swaps the sides of the crop box.
        let (across, down) = (info.crop[2] - info.crop[0], info.crop[3] - info.crop[1]);
        let (width, height) = if info.rotation.is_multiple_of(180) { (across, down) } else { (down, across) };
        for (suffix, left, top) in [(" both", Some(72.5), Some(120.25)), (" top", None, Some(200.0)), (" left", Some(50.0), None)] {
            let title = format!("Page {} rotated {}{suffix}", page + 1, info.rotation);
            let [user_left, user_top] = info.xyz_for_view(left, top);
            let (user_left, user_top) = (user_left.map(f64::from), user_top.map(f64::from));
            s.apply(id, Edit::AddBookmark { parent: vec![], index: usize::MAX, title: title.clone(), page, left: user_left, top: user_top }).unwrap();
            let outline = s.get(id).unwrap().info.outline.clone();
            let item = outline.iter().find(|b| b.title == title).unwrap();
            assert_eq!(item.page, Some(page), "{title}");
            let DestView::Xyz { left: l, top: t, zoom } = item.view else { panic!("{title}: {:?}", item.view) };
            assert_eq!(zoom, None, "the zoom is kept: {title}");
            let [x, y] = info.dest_fraction(l, t, 0);
            near(x.map(|x| x * width), left, &format!("{title} left"));
            near(y.map(|y| y * height), top, &format!("{title} top"));
        }
    }
    // No position is the page top at the reader's zoom, as before.
    s.apply(id, Edit::AddBookmark { parent: vec![], index: usize::MAX, title: "Plain".into(), page: 2, left: None, top: None }).unwrap();
    let plain = s.get(id).unwrap().info.outline.iter().find(|b| b.title == "Plain").unwrap().view;
    assert_eq!(plain, DestView::Xyz { left: None, top: None, zoom: None });

    // It survives a save and reopen.
    let saved = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let reopened = again.open("placed.pdf", None, saved, None).unwrap();
    let outline = again.get(reopened).unwrap().info.outline.clone();
    let turned = outline.iter().find(|b| b.title == "Page 4 rotated 270 both").unwrap();
    let info = again.get(reopened).unwrap().info.pages[3].clone();
    let DestView::Xyz { left, top, .. } = turned.view else { panic!("{:?}", turned.view) };
    let [x, y] = info.dest_fraction(left, top, 0);
    near(x.map(|x| x * 400.0), Some(72.5), "reopened left");
    near(y.map(|y| y * 300.0), Some(120.25), "reopened top");
}
