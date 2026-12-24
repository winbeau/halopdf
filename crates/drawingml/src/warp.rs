//! WordArt text warps (DrawingML `a:bodyPr/a:prstTxWarp`): the adjust values each preset has.

/// Default adjust values of a warp preset (`adj`, or `adj1`, `adj2`); empty for unknown presets.
pub fn adjust_defaults(name: &str) -> &'static [f64] {
    match name {
        "textPlain" => &[50_000.0],
        "textStop" => &[25_000.0],
        "textTriangle" | "textTriangleInverted" => &[50_000.0],
        "textChevron" => &[25_000.0],
        "textChevronInverted" => &[75_000.0],
        "textRingInside" | "textRingOutside" => &[60_000.0],
        "textArchUp" | "textCircle" | "textButton" => &[10_800_000.0],
        "textArchDown" => &[0.0],
        "textArchUpPour" | "textCirclePour" | "textButtonPour" => &[10_800_000.0, 50_000.0],
        "textArchDownPour" => &[0.0, 25_000.0],
        "textCurveUp" | "textCurveDown" => &[45_977.0],
        "textCanUp" => &[85_000.0],
        "textCanDown" => &[14_286.0],
        "textWave1" | "textWave2" => &[12_500.0, 0.0],
        "textDoubleWave1" | "textWave4" => &[6_250.0, 0.0],
        "textInflate" | "textDeflate" => &[18_750.0],
        "textInflateBottom" => &[60_000.0],
        "textDeflateBottom" | "textDeflateTop" => &[50_000.0],
        "textInflateTop" => &[40_000.0],
        "textDeflateInflate" => &[35_000.0],
        "textDeflateInflateDeflate" => &[25_000.0],
        "textFadeRight" | "textFadeLeft" | "textFadeUp" | "textFadeDown" => &[33_333.0],
        "textSlantUp" => &[55_556.0],
        "textSlantDown" => &[44_444.0],
        "textCascadeUp" | "textCascadeDown" => &[44_444.0],
        _ => &[],
    }
}

/// Number of adjust values a warp preset takes.
pub fn adjust_count(name: &str) -> usize {
    adjust_defaults(name).len()
}
