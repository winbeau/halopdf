//! Fill and border of text boxes and callouts, saved and read back.

use halopdf_engine::{Edit, LineEnding, NewAnnotation, Session, Shape, Style};

/// A text box and a callout take a fill and a border width, keep them through a save, and a fill
/// removed afterwards stays removed through the next one.
#[test]
fn text_box_and_callout_fill_and_border_survive_a_save() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("a.pdf", None, blank, None).unwrap();
    let shapes = [
        Shape::TextBox { rect: [80.0, 300.0, 180.0, 360.0], font_size: 12.0 },
        Shape::Callout {
            rect: [80.0, 200.0, 180.0, 260.0],
            knee: [60.0, 180.0],
            point: [20.0, 160.0],
            font_size: 12.0,
            ending: LineEnding::OpenArrow,
        },
    ];
    for shape in shapes {
        let style = Style::default_for(&shape);
        s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: "Example".into(), author: "Ada".into() })).unwrap();
    }
    let boxes: Vec<usize> = s.get(id).unwrap().info.annotations.iter().filter(|a| a.subtype == "FreeText").map(|a| a.index).collect();
    assert_eq!(boxes.len(), 2);
    for &index in &boxes {
        s.apply(id, Edit::StyleAnnotation { page: 0, index, color: None, opacity: None, width: Some(3.0), endings: None }).unwrap();
        s.apply(id, Edit::FillAnnotation { page: 0, index, fill: Some([1.0; 3]) }).unwrap();
    }
    let mut reader = Session::new();
    let saved = reader.open("filled.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    for &index in &boxes {
        let props = reader.get(saved).unwrap().comment_props(0, index).unwrap();
        assert_eq!((props.fill, props.width), (Some([1.0; 3]), Some(3.0)), "comment {index}");
    }
    for &index in &boxes {
        s.apply(id, Edit::FillAnnotation { page: 0, index, fill: None }).unwrap();
    }
    let transparent = reader.open("transparent.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    for &index in &boxes {
        let props = reader.get(transparent).unwrap().comment_props(0, index).unwrap();
        assert_eq!((props.fill, props.width), (None, Some(3.0)), "comment {index}: the border stays");
    }
}
