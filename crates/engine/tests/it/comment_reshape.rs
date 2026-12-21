//! Reshaping a line, connected lines or a polygon by their points.

use halopdf_engine::{Edit, LineEnding, NewAnnotation, Session, Shape, Style};

/// Reshaping a line, connected lines or a polygon replaces its points in one undo step; the
/// comment then lists the points it takes, and a wrong number of points for a line is refused with
/// the comment as it was.
#[test]
fn comments_are_reshaped_by_their_points_in_one_undo_step() {
    let mut s = Session::new();
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("a.pdf", None, blank, None).unwrap();
    let shapes = [
        Shape::Line { from: [20.0, 40.0], to: [120.0, 40.0], start: LineEnding::None, end: LineEnding::None },
        Shape::PolyLine { vertices: vec![[20.0, 100.0], [60.0, 140.0], [100.0, 100.0]], start: LineEnding::None, end: LineEnding::None },
        Shape::Polygon { vertices: vec![[20.0, 200.0], [100.0, 200.0], [60.0, 260.0]], cloud: false },
    ];
    let reshaped: [Vec<[f64; 2]>; 3] = [
        vec![[20.0, 40.0], [20.0, 140.0]],
        vec![[20.0, 100.0], [60.0, 160.0], [100.0, 100.0], [140.0, 160.0]],
        vec![[20.0, 200.0], [100.0, 200.0], [100.0, 280.0], [20.0, 280.0]],
    ];
    let points = |s: &Session, index: usize| -> Vec<[f64; 2]> {
        s.get(id)
            .unwrap()
            .info
            .annotations
            .iter()
            .find(|a| a.index == index)
            .unwrap()
            .points
            .iter()
            .map(|p| [f64::from(p[0]), f64::from(p[1])])
            .collect()
    };
    for (index, (shape, new)) in shapes.into_iter().zip(reshaped).enumerate() {
        let before: Vec<[f64; 2]> = match &shape {
            Shape::Line { from, to, .. } => vec![*from, *to],
            Shape::PolyLine { vertices, .. } | Shape::Polygon { vertices, .. } => vertices.clone(),
            _ => unreachable!(),
        };
        let style = Style::default_for(&shape);
        s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Ada".into() })).unwrap();
        assert_eq!(points(&s, index), before, "the points it takes");
        s.apply(id, Edit::ReshapeAnnotation { page: 0, index, points: new.clone() }).unwrap();
        assert_eq!(points(&s, index), new, "reshaped");
        assert_eq!(s.get(id).unwrap().can_undo(), Some("Reshape comment"));
        s.undo(id).unwrap();
        assert_eq!(points(&s, index), before, "one undo step puts the points back");
    }
    // A line has two ends.
    let bytes = s.get(id).unwrap().bytes.clone();
    assert!(s.apply(id, Edit::ReshapeAnnotation { page: 0, index: 0, points: vec![[1.0, 2.0]] }).is_err());
    assert!(std::sync::Arc::ptr_eq(&s.get(id).unwrap().bytes, &bytes), "a refused reshape changes nothing");
}
