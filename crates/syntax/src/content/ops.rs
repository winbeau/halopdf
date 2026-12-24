//! Content stream operators.

use crate::content::{Instruction, OPERANDS_THRESHOLD, Operator, OperatorTrait, Stack};
use crate::object;
use crate::object::Array;
use crate::object::Name;
use crate::object::Number;
use crate::object::Object;
use crate::object::Stream;
use smallvec::{SmallVec, smallvec};

use crate::content::macros::{op_all, op_impl, op0, op1, op2, op3, op4, op6};

/// The operator `BX`.
#[derive(Debug, PartialEq, Clone)]
pub struct BeginCompatibility;
op0!(BeginCompatibility, "BX");

/// The operator `EX`.
#[derive(Debug, PartialEq, Clone)]
pub struct EndCompatibility;
op0!(EndCompatibility, "EX");

/// The operator `q`.
#[derive(Debug, PartialEq, Clone)]
pub struct SaveState;
op0!(SaveState, "q");

/// The operator `Q`.
#[derive(Debug, PartialEq, Clone)]
pub struct RestoreState;
op0!(RestoreState, "Q");

/// The operator `cm`.
#[derive(Debug, PartialEq, Clone)]
pub struct Transform(pub Number, pub Number, pub Number, pub Number, pub Number, pub Number);
op6!(Transform, "cm");

/// The operator `w`.
#[derive(Debug, PartialEq, Clone)]
pub struct LineWidth(pub Number);
op1!(LineWidth, "w");

/// The operator `J`.
#[derive(Debug, PartialEq, Clone)]
pub struct LineCap(pub Number);
op1!(LineCap, "J");

/// The operator `j`.
#[derive(Debug, PartialEq, Clone)]
pub struct LineJoin(pub Number);
op1!(LineJoin, "j");

/// The operator `M`.
#[derive(Debug, PartialEq, Clone)]
pub struct MiterLimit(pub Number);
op1!(MiterLimit, "M");

/// The operator `d`.
#[derive(Debug, PartialEq, Clone)]
pub struct DashPattern<'b, 'a>(pub &'b Array<'a>, pub Number);
op2!(DashPattern<'b, 'a>, "d");

/// The operator `ri`.
#[derive(Debug, PartialEq, Clone)]
pub struct RenderingIntent<'b, 'a>(pub &'b Name<'a>);
op1!(RenderingIntent<'b, 'a>, "ri");

/// The operator `i`.
#[derive(Debug, PartialEq, Clone)]
pub struct FlatnessTolerance(pub Number);
op1!(FlatnessTolerance, "i");

/// The operator `gs`.
#[derive(Debug, PartialEq, Clone)]
pub struct SetGraphicsState<'b, 'a>(pub &'b Name<'a>);
op1!(SetGraphicsState<'b, 'a>, "gs");

/// The operator `m`.
#[derive(Debug, PartialEq, Clone)]
pub struct MoveTo(pub Number, pub Number);
op2!(MoveTo, "m");

/// The operator `l`.
#[derive(Debug, PartialEq, Clone)]
pub struct LineTo(pub Number, pub Number);
op2!(LineTo, "l");

/// The operator `c`.
#[derive(Debug, PartialEq, Clone)]
pub struct CubicTo(pub Number, pub Number, pub Number, pub Number, pub Number, pub Number);
op6!(CubicTo, "c");

/// The operator `v`.
#[derive(Debug, PartialEq, Clone)]
pub struct CubicStartTo(pub Number, pub Number, pub Number, pub Number);
op4!(CubicStartTo, "v");

/// The operator `y`.
#[derive(Debug, PartialEq, Clone)]
pub struct CubicEndTo(pub Number, pub Number, pub Number, pub Number);
op4!(CubicEndTo, "y");

/// The operator `h`.
#[derive(Debug, PartialEq, Clone)]
pub struct ClosePath;
op0!(ClosePath, "h");

/// The operator `re`.
#[derive(Debug, PartialEq, Clone)]
pub struct RectPath(pub Number, pub Number, pub Number, pub Number);
op4!(RectPath, "re");

/// The operator `S`.
#[derive(Debug, PartialEq, Clone)]
pub struct StrokePath;
op0!(StrokePath, "S");

/// The operator `s`.
#[derive(Debug, PartialEq, Clone)]
pub struct CloseAndStrokePath;
op0!(CloseAndStrokePath, "s");

/// The operator `f`.
#[derive(Debug, PartialEq, Clone)]
pub struct FillPathNonZero;
op0!(FillPathNonZero, "f");

/// The operator `F`.
#[derive(Debug, PartialEq, Clone)]
pub struct FillPathNonZeroCompatibility;
op0!(FillPathNonZeroCompatibility, "F");

/// The operator `f*`.
#[derive(Debug, PartialEq, Clone)]
pub struct FillPathEvenOdd;
op0!(FillPathEvenOdd, "f*");

/// The operator `B`.
#[derive(Debug, PartialEq, Clone)]
pub struct FillAndStrokeNonZero;
op0!(FillAndStrokeNonZero, "B");

/// The operator `B*`.
#[derive(Debug, PartialEq, Clone)]
pub struct FillAndStrokeEvenOdd;
op0!(FillAndStrokeEvenOdd, "B*");

/// The operator `b`.
#[derive(Debug, PartialEq, Clone)]
pub struct CloseFillAndStrokeNonZero;
op0!(CloseFillAndStrokeNonZero, "b");

/// The operator `b*`.
#[derive(Debug, PartialEq, Clone)]
pub struct CloseFillAndStrokeEvenOdd;
op0!(CloseFillAndStrokeEvenOdd, "b*");

/// The operator `n`.
#[derive(Debug, PartialEq, Clone)]
pub struct EndPath;
op0!(EndPath, "n");

/// The operator `W`.
#[derive(Debug, PartialEq, Clone)]
pub struct ClipNonZero;
op0!(ClipNonZero, "W");

/// The operator `W*`.
#[derive(Debug, PartialEq, Clone)]
pub struct ClipEvenOdd;
op0!(ClipEvenOdd, "W*");

/// The operator `CS`.
#[derive(Debug, PartialEq, Clone)]
pub struct ColorSpaceStroke<'b, 'a>(pub &'b Name<'a>);
op1!(ColorSpaceStroke<'b, 'a>, "CS");

/// The operator `cs`.
#[derive(Debug, PartialEq, Clone)]
pub struct ColorSpaceNonStroke<'b, 'a>(pub &'b Name<'a>);
op1!(ColorSpaceNonStroke<'b, 'a>, "cs");

/// The operator `SC`.
#[derive(Debug, PartialEq, Clone)]
pub struct StrokeColor(pub SmallVec<[Number; OPERANDS_THRESHOLD]>);
op_all!(StrokeColor, "SC");

/// The operator `sc`.
#[derive(Debug, PartialEq, Clone)]
pub struct NonStrokeColor(pub SmallVec<[Number; OPERANDS_THRESHOLD]>);
op_all!(NonStrokeColor, "sc");

/// The operator `G`.
#[derive(Debug, PartialEq, Clone)]
pub struct StrokeColorDeviceGray(pub Number);
op1!(StrokeColorDeviceGray, "G");

/// The operator `g`.
#[derive(Debug, PartialEq, Clone)]
pub struct NonStrokeColorDeviceGray(pub Number);
op1!(NonStrokeColorDeviceGray, "g");

/// The operator `RG`.
#[derive(Debug, PartialEq, Clone)]
pub struct StrokeColorDeviceRgb(pub Number, pub Number, pub Number);
op3!(StrokeColorDeviceRgb, "RG");

/// The operator `rg`.
#[derive(Debug, PartialEq, Clone)]
pub struct NonStrokeColorDeviceRgb(pub Number, pub Number, pub Number);
op3!(NonStrokeColorDeviceRgb, "rg");

/// The operator `K`.
#[derive(Debug, PartialEq, Clone)]
pub struct StrokeColorCmyk(pub Number, pub Number, pub Number, pub Number);
op4!(StrokeColorCmyk, "K");

/// The operator `k`.
#[derive(Debug, PartialEq, Clone)]
pub struct NonStrokeColorCmyk(pub Number, pub Number, pub Number, pub Number);
op4!(NonStrokeColorCmyk, "k");

/// The operator `sh`.
#[derive(Debug, PartialEq, Clone)]
pub struct Shading<'b, 'a>(pub &'b Name<'a>);
op1!(Shading<'b, 'a>, "sh");

/// The operator `Do`.
#[derive(Debug, PartialEq, Clone)]
pub struct XObject<'b, 'a>(pub &'b Name<'a>);
op1!(XObject<'b, 'a>, "Do");

/// The operator `BI`.
#[derive(Debug, PartialEq, Clone)]
pub struct InlineImage<'b, 'a>(pub &'b Stream<'a>);
op1!(InlineImage<'b, 'a>, "BI");

/// The operator `Tc`.
#[derive(Debug, PartialEq, Clone)]
pub struct CharacterSpacing(pub Number);
op1!(CharacterSpacing, "Tc");

/// The operator `Tw`.
#[derive(Debug, PartialEq, Clone)]
pub struct WordSpacing(pub Number);
op1!(WordSpacing, "Tw");

/// The operator `Tz`.
#[derive(Debug, PartialEq, Clone)]
pub struct HorizontalScaling(pub Number);
op1!(HorizontalScaling, "Tz");

/// The operator `TL`.
#[derive(Debug, PartialEq, Clone)]
pub struct TextLeading(pub Number);
op1!(TextLeading, "TL");

/// The operator `Tf`.
#[derive(Debug, PartialEq, Clone)]
pub struct TextFont<'b, 'a>(pub &'b Name<'a>, pub Number);
op2!(TextFont<'b, 'a>, "Tf");

/// The operator `Tr`.
#[derive(Debug, PartialEq, Clone)]
pub struct TextRenderingMode(pub Number);
op1!(TextRenderingMode, "Tr");

/// The operator `Ts`.
#[derive(Debug, PartialEq, Clone)]
pub struct TextRise(pub Number);
op1!(TextRise, "Ts");

/// The operator `BT`.
#[derive(Debug, PartialEq, Clone)]
pub struct BeginText;
op0!(BeginText, "BT");

/// The operator `ET`.
#[derive(Debug, PartialEq, Clone)]
pub struct EndText;
op0!(EndText, "ET");

/// The operator `Td`.
#[derive(Debug, PartialEq, Clone)]
pub struct NextLine(pub Number, pub Number);
op2!(NextLine, "Td");

/// The operator `TD`.
#[derive(Debug, PartialEq, Clone)]
pub struct NextLineAndSetLeading(pub Number, pub Number);
op2!(NextLineAndSetLeading, "TD");

/// The operator `Tm`.
#[derive(Debug, PartialEq, Clone)]
pub struct SetTextMatrix(pub Number, pub Number, pub Number, pub Number, pub Number, pub Number);
op6!(SetTextMatrix, "Tm");

/// The operator `T*`.
#[derive(Debug, PartialEq, Clone)]
pub struct NextLineUsingLeading;
op0!(NextLineUsingLeading, "T*");

/// The operator `Tj`.
#[derive(Debug, PartialEq, Clone)]
pub struct ShowText<'b, 'a>(pub &'b object::String<'a>);
op1!(ShowText<'b, 'a>, "Tj");

/// The operator `'`.
#[derive(Debug, PartialEq, Clone)]
pub struct NextLineAndShowText<'b, 'a>(pub &'b object::String<'a>);
op1!(NextLineAndShowText<'b, 'a>, "'");

/// The operator `"`.
#[derive(Debug, PartialEq, Clone)]
pub struct ShowTextWithParameters<'b, 'a>(pub Number, pub Number, pub &'b object::String<'a>);
op3!(ShowTextWithParameters<'b, 'a>, "\"");

/// The operator `TJ`.
#[derive(Debug, PartialEq, Clone)]
pub struct ShowTexts<'b, 'a>(pub &'b Array<'a>);
op1!(ShowTexts<'b, 'a>, "TJ");

/// The operator `d0`.
#[derive(Debug, PartialEq, Clone)]
pub struct ColorGlyph(pub Number, pub Number);
op2!(ColorGlyph, "d0");

/// The operator `d1`.
#[derive(Debug, PartialEq, Clone)]
pub struct ShapeGlyph(pub Number, pub Number, pub Number, pub Number, pub Number, pub Number);
op6!(ShapeGlyph, "d1");

/// The operator `MP`.
#[derive(Debug, PartialEq, Clone)]
pub struct MarkedContentPoint<'b, 'a>(pub &'b Name<'a>);
op1!(MarkedContentPoint<'b, 'a>, "MP");

/// The operator `DP`.
#[derive(Debug, PartialEq, Clone)]
pub struct MarkedContentPointWithProperties<'b, 'a>(pub &'b Name<'a>, pub &'b Object<'a>);
op2!(MarkedContentPointWithProperties<'b, 'a>, "DP");

/// The operator `BMC`.
#[derive(Debug, PartialEq, Clone)]
pub struct BeginMarkedContent<'b, 'a>(pub &'b Name<'a>);
op1!(BeginMarkedContent<'b, 'a>, "BMC");

/// The operator `BDC`.
#[derive(Debug, PartialEq, Clone)]
pub struct BeginMarkedContentWithProperties<'b, 'a>(pub &'b Name<'a>, pub &'b Object<'a>);
op2!(BeginMarkedContentWithProperties<'b, 'a>, "BDC");

/// The operator `EMC`.
#[derive(Debug, PartialEq, Clone)]
pub struct EndMarkedContent;
op0!(EndMarkedContent, "EMC");

/// An operator with its operands.
#[derive(Debug, PartialEq, Clone)]
pub enum TypedInstruction<'b, 'a> {
    /// The operator `BX`.
    BeginCompatibility(BeginCompatibility),
    /// The operator `EX`.
    EndCompatibility(EndCompatibility),
    /// The operator `q`.
    SaveState(SaveState),
    /// The operator `Q`.
    RestoreState(RestoreState),
    /// The operator `cm`.
    Transform(Transform),
    /// The operator `w`.
    LineWidth(LineWidth),
    /// The operator `J`.
    LineCap(LineCap),
    /// The operator `j`.
    LineJoin(LineJoin),
    /// The operator `M`.
    MiterLimit(MiterLimit),
    /// The operator `d`.
    DashPattern(DashPattern<'b, 'a>),
    /// The operator `ri`.
    RenderingIntent(RenderingIntent<'b, 'a>),
    /// The operator `i`.
    FlatnessTolerance(FlatnessTolerance),
    /// The operator `gs`.
    SetGraphicsState(SetGraphicsState<'b, 'a>),
    /// The operator `m`.
    MoveTo(MoveTo),
    /// The operator `l`.
    LineTo(LineTo),
    /// The operator `c`.
    CubicTo(CubicTo),
    /// The operator `v`.
    CubicStartTo(CubicStartTo),
    /// The operator `y`.
    CubicEndTo(CubicEndTo),
    /// The operator `h`.
    ClosePath(ClosePath),
    /// The operator `re`.
    RectPath(RectPath),
    /// The operator `S`.
    StrokePath(StrokePath),
    /// The operator `s`.
    CloseAndStrokePath(CloseAndStrokePath),
    /// The operator `f`.
    FillPathNonZero(FillPathNonZero),
    /// The operator `F`.
    FillPathNonZeroCompatibility(FillPathNonZeroCompatibility),
    /// The operator `f*`.
    FillPathEvenOdd(FillPathEvenOdd),
    /// The operator `B`.
    FillAndStrokeNonZero(FillAndStrokeNonZero),
    /// The operator `B*`.
    FillAndStrokeEvenOdd(FillAndStrokeEvenOdd),
    /// The operator `b`.
    CloseFillAndStrokeNonZero(CloseFillAndStrokeNonZero),
    /// The operator `b*`.
    CloseFillAndStrokeEvenOdd(CloseFillAndStrokeEvenOdd),
    /// The operator `n`.
    EndPath(EndPath),
    /// The operator `W`.
    ClipNonZero(ClipNonZero),
    /// The operator `W*`.
    ClipEvenOdd(ClipEvenOdd),
    /// The operator `CS`.
    ColorSpaceStroke(ColorSpaceStroke<'b, 'a>),
    /// The operator `cs`.
    ColorSpaceNonStroke(ColorSpaceNonStroke<'b, 'a>),
    /// The operator `SC`.
    StrokeColor(StrokeColor),
    /// The operator `SCN`.
    StrokeColorNamed(StrokeColorNamed<'b, 'a>),
    /// The operator `sc`.
    NonStrokeColor(NonStrokeColor),
    /// The operator `scn`.
    NonStrokeColorNamed(NonStrokeColorNamed<'b, 'a>),
    /// The operator `G`.
    StrokeColorDeviceGray(StrokeColorDeviceGray),
    /// The operator `g`.
    NonStrokeColorDeviceGray(NonStrokeColorDeviceGray),
    /// The operator `RG`.
    StrokeColorDeviceRgb(StrokeColorDeviceRgb),
    /// The operator `rg`.
    NonStrokeColorDeviceRgb(NonStrokeColorDeviceRgb),
    /// The operator `K`.
    StrokeColorCmyk(StrokeColorCmyk),
    /// The operator `k`.
    NonStrokeColorCmyk(NonStrokeColorCmyk),
    /// The operator `sh`.
    Shading(Shading<'b, 'a>),
    /// The operator `Do`.
    XObject(XObject<'b, 'a>),
    /// The operator `BI`.
    InlineImage(InlineImage<'b, 'a>),
    /// The operator `Tc`.
    CharacterSpacing(CharacterSpacing),
    /// The operator `Tw`.
    WordSpacing(WordSpacing),
    /// The operator `Tz`.
    HorizontalScaling(HorizontalScaling),
    /// The operator `TL`.
    TextLeading(TextLeading),
    /// The operator `Tf`.
    TextFont(TextFont<'b, 'a>),
    /// The operator `Tr`.
    TextRenderingMode(TextRenderingMode),
    /// The operator `Ts`.
    TextRise(TextRise),
    /// The operator `BT`.
    BeginText(BeginText),
    /// The operator `ET`.
    EndText(EndText),
    /// The operator `Td`.
    NextLine(NextLine),
    /// The operator `TD`.
    NextLineAndSetLeading(NextLineAndSetLeading),
    /// The operator `Tm`.
    SetTextMatrix(SetTextMatrix),
    /// The operator `T*`.
    NextLineUsingLeading(NextLineUsingLeading),
    /// The operator `Tj`.
    ShowText(ShowText<'b, 'a>),
    /// The operator `'`.
    NextLineAndShowText(NextLineAndShowText<'b, 'a>),
    /// The operator `"`.
    ShowTextWithParameters(ShowTextWithParameters<'b, 'a>),
    /// The operator `TJ`.
    ShowTexts(ShowTexts<'b, 'a>),
    /// The operator `d0`.
    ColorGlyph(ColorGlyph),
    /// The operator `d1`.
    ShapeGlyph(ShapeGlyph),
    /// The operator `MP`.
    MarkedContentPoint(MarkedContentPoint<'b, 'a>),
    /// The operator `DP`.
    MarkedContentPointWithProperties(MarkedContentPointWithProperties<'b, 'a>),
    /// The operator `BMC`.
    BeginMarkedContent(BeginMarkedContent<'b, 'a>),
    /// The operator `BDC`.
    BeginMarkedContentWithProperties(BeginMarkedContentWithProperties<'b, 'a>),
    /// The operator `EMC`.
    EndMarkedContent(EndMarkedContent),
    /// Any other operator, or one whose operands do not fit it.
    Fallback(&'b Operator<'a>),
}

impl<'b, 'a> TypedInstruction<'b, 'a> {
    #[inline(always)]
    pub(crate) fn dispatch(instruction: &Instruction<'b, 'a>) -> Option<Self> {
        let operands = instruction.operands;
        match instruction.operator.as_ref() {
            b"BX" => BeginCompatibility::from_stack(operands).map(Into::into),
            b"EX" => EndCompatibility::from_stack(operands).map(Into::into),
            b"q" => SaveState::from_stack(operands).map(Into::into),
            b"Q" => RestoreState::from_stack(operands).map(Into::into),
            b"cm" => Transform::from_stack(operands).map(Into::into),
            b"w" => LineWidth::from_stack(operands).map(Into::into),
            b"J" => LineCap::from_stack(operands).map(Into::into),
            b"j" => LineJoin::from_stack(operands).map(Into::into),
            b"M" => MiterLimit::from_stack(operands).map(Into::into),
            b"d" => DashPattern::from_stack(operands).map(Into::into),
            b"ri" => RenderingIntent::from_stack(operands).map(Into::into),
            b"i" => FlatnessTolerance::from_stack(operands).map(Into::into),
            b"gs" => SetGraphicsState::from_stack(operands).map(Into::into),
            b"m" => MoveTo::from_stack(operands).map(Into::into),
            b"l" => LineTo::from_stack(operands).map(Into::into),
            b"c" => CubicTo::from_stack(operands).map(Into::into),
            b"v" => CubicStartTo::from_stack(operands).map(Into::into),
            b"y" => CubicEndTo::from_stack(operands).map(Into::into),
            b"h" => ClosePath::from_stack(operands).map(Into::into),
            b"re" => RectPath::from_stack(operands).map(Into::into),
            b"S" => StrokePath::from_stack(operands).map(Into::into),
            b"s" => CloseAndStrokePath::from_stack(operands).map(Into::into),
            b"f" => FillPathNonZero::from_stack(operands).map(Into::into),
            b"F" => FillPathNonZeroCompatibility::from_stack(operands).map(Into::into),
            b"f*" => FillPathEvenOdd::from_stack(operands).map(Into::into),
            b"B" => FillAndStrokeNonZero::from_stack(operands).map(Into::into),
            b"B*" => FillAndStrokeEvenOdd::from_stack(operands).map(Into::into),
            b"b" => CloseFillAndStrokeNonZero::from_stack(operands).map(Into::into),
            b"b*" => CloseFillAndStrokeEvenOdd::from_stack(operands).map(Into::into),
            b"n" => EndPath::from_stack(operands).map(Into::into),
            b"W" => ClipNonZero::from_stack(operands).map(Into::into),
            b"W*" => ClipEvenOdd::from_stack(operands).map(Into::into),
            b"CS" => ColorSpaceStroke::from_stack(operands).map(Into::into),
            b"cs" => ColorSpaceNonStroke::from_stack(operands).map(Into::into),
            b"SC" => StrokeColor::from_stack(operands).map(Into::into),
            b"SCN" => StrokeColorNamed::from_stack(operands).map(Into::into),
            b"sc" => NonStrokeColor::from_stack(operands).map(Into::into),
            b"scn" => NonStrokeColorNamed::from_stack(operands).map(Into::into),
            b"G" => StrokeColorDeviceGray::from_stack(operands).map(Into::into),
            b"g" => NonStrokeColorDeviceGray::from_stack(operands).map(Into::into),
            b"RG" => StrokeColorDeviceRgb::from_stack(operands).map(Into::into),
            b"rg" => NonStrokeColorDeviceRgb::from_stack(operands).map(Into::into),
            b"K" => StrokeColorCmyk::from_stack(operands).map(Into::into),
            b"k" => NonStrokeColorCmyk::from_stack(operands).map(Into::into),
            b"sh" => Shading::from_stack(operands).map(Into::into),
            b"Do" => XObject::from_stack(operands).map(Into::into),
            b"BI" => InlineImage::from_stack(operands).map(Into::into),
            b"Tc" => CharacterSpacing::from_stack(operands).map(Into::into),
            b"Tw" => WordSpacing::from_stack(operands).map(Into::into),
            b"Tz" => HorizontalScaling::from_stack(operands).map(Into::into),
            b"TL" => TextLeading::from_stack(operands).map(Into::into),
            b"Tf" => TextFont::from_stack(operands).map(Into::into),
            b"Tr" => TextRenderingMode::from_stack(operands).map(Into::into),
            b"Ts" => TextRise::from_stack(operands).map(Into::into),
            b"BT" => BeginText::from_stack(operands).map(Into::into),
            b"ET" => EndText::from_stack(operands).map(Into::into),
            b"Td" => NextLine::from_stack(operands).map(Into::into),
            b"TD" => NextLineAndSetLeading::from_stack(operands).map(Into::into),
            b"Tm" => SetTextMatrix::from_stack(operands).map(Into::into),
            b"T*" => NextLineUsingLeading::from_stack(operands).map(Into::into),
            b"Tj" => ShowText::from_stack(operands).map(Into::into),
            b"'" => NextLineAndShowText::from_stack(operands).map(Into::into),
            b"\"" => ShowTextWithParameters::from_stack(operands).map(Into::into),
            b"TJ" => ShowTexts::from_stack(operands).map(Into::into),
            b"d0" => ColorGlyph::from_stack(operands).map(Into::into),
            b"d1" => ShapeGlyph::from_stack(operands).map(Into::into),
            b"MP" => MarkedContentPoint::from_stack(operands).map(Into::into),
            b"DP" => MarkedContentPointWithProperties::from_stack(operands).map(Into::into),
            b"BMC" => BeginMarkedContent::from_stack(operands).map(Into::into),
            b"BDC" => BeginMarkedContentWithProperties::from_stack(operands).map(Into::into),
            b"EMC" => EndMarkedContent::from_stack(operands).map(Into::into),
            _ => Some(Self::Fallback(instruction.operator)),
        }
    }
}

// Need to special-case those because they have variable arguments.

fn parse_named_color<'b, 'a>(objects: &'b [Object<'a>]) -> Option<(SmallVec<[Number; OPERANDS_THRESHOLD]>, Option<&'b Name<'a>>)> {
    let mut nums = smallvec![];
    let mut name = None;

    for o in objects {
        match o {
            Object::Number(n) => nums.push(*n),
            Object::Name(n) => name = Some(n),
            _ => {
                warn!("encountered unknown object {o:?} when parsing scn/SCN");

                return None;
            }
        }
    }

    Some((nums, name))
}

/// The operator `SCN`.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeColorNamed<'b, 'a>(pub SmallVec<[Number; OPERANDS_THRESHOLD]>, pub Option<&'b Name<'a>>);

op_impl!(StrokeColorNamed<'b, 'a>, "SCN", u8::MAX as usize, |stack: &'b Stack<'a>| {
    let (nums, name) = parse_named_color(stack.as_slice())?;
    Some(StrokeColorNamed(nums, name))
});

/// The operator `scn`.
#[derive(Debug, PartialEq, Clone)]
pub struct NonStrokeColorNamed<'b, 'a>(pub SmallVec<[Number; OPERANDS_THRESHOLD]>, pub Option<&'b Name<'a>>);

op_impl!(NonStrokeColorNamed<'b, 'a>, "scn", u8::MAX as usize, |stack: &'b Stack<'a>| {
    let (nums, name) = parse_named_color(stack.as_slice())?;
    Some(NonStrokeColorNamed(nums, name))
});

#[cfg(test)]
mod tests {
    use crate::content::TypedIter;
    use crate::content::ops::{
        BeginMarkedContentWithProperties, ClosePath, EndMarkedContent, FillPathNonZero, LineTo, MarkedContentPointWithProperties, MoveTo,
        NonStrokeColorDeviceRgb, NonStrokeColorNamed, SetGraphicsState, StrokeColorNamed, Transform, TypedInstruction,
    };
    use crate::object::Name;
    use crate::object::Number;
    use crate::object::Object;
    use crate::object::{Dict, FromBytes};
    fn n(num: i32) -> Number {
        Number::from_i32(num)
    }

    #[test]
    fn basic_ops_1() {
        let input = b"
1 0 0 -1 0 200 cm
/g0 gs
1 0 0 rg
";

        let mut iter = TypedIter::new(input);

        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::Transform(Transform(a, b, c, d, e, f)))
                if [a, b, c, d, e, f] == [n(1), n(0), n(0), n(-1), n(0), n(200)]
        ));
        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::SetGraphicsState(SetGraphicsState(name)))
                if name.as_ref() == b"g0"
        ));
        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::NonStrokeColorDeviceRgb(NonStrokeColorDeviceRgb(r, g, b)))
                if [r, g, b] == [n(1), n(0), n(0)]
        ));
        assert!(iter.next_op().is_none());
    }

    #[test]
    fn basic_ops_2() {
        let input = b"
20 20 m
180 20 l
180 180 l
20 180 l
h
f
";

        let mut iter = TypedIter::new(input);

        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::MoveTo(MoveTo(x, y))) if [x, y] == [n(20), n(20)]
        ));
        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(180), n(20)]
        ));
        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(180), n(180)]
        ));
        assert!(matches!(
            iter.next_op(),
            Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(20), n(180)]
        ));
        assert!(matches!(iter.next_op(), Some(TypedInstruction::ClosePath(ClosePath))));
        assert!(matches!(iter.next_op(), Some(TypedInstruction::FillPathNonZero(FillPathNonZero))));
        assert!(iter.next_op().is_none());
    }

    /// PdfCraft patch (28): a twelve-ink DeviceN colour's `scn` keeps all twelve operands, and
    /// the instructions after it are still read (#4260). The eleventh operand ended the stream.
    #[test]
    fn scn_with_twelve_components_keeps_them_all() {
        let input = b"1 2 3 4 5 6 7 8 9 10 11 12 scn 0 0 10 10 re f";
        let mut iter = TypedIter::new(input);

        match iter.next_op() {
            Some(TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(nums, None))) => {
                let expected = (1..=12).map(Number::from_i32).collect::<Vec<_>>();
                assert_eq!(nums.as_slice(), expected.as_slice());
            }
            other => panic!("unexpected instruction: {other:?}"),
        }
        assert!(matches!(iter.next_op(), Some(TypedInstruction::RectPath(_))));
        assert!(matches!(iter.next_op(), Some(TypedInstruction::FillPathNonZero(_))));
        assert!(iter.next_op().is_none());
    }

    /// PdfCraft patch (28): past the operand cap the oldest operands are dropped, in order, and
    /// the operator reads the ones nearest to it.
    #[test]
    fn operands_past_the_cap_keep_the_latest_in_order() {
        let mut input = String::new();
        for i in 0..600 {
            input.push_str(&format!("{i} "));
        }
        input.push_str("scn 0 1 0 rg");
        let mut iter = TypedIter::new(input.as_bytes());

        match iter.next_op() {
            Some(TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(nums, None))) => {
                let expected = (344..600).map(Number::from_i32).collect::<Vec<_>>();
                assert_eq!(nums.as_slice(), expected.as_slice());
            }
            other => panic!("unexpected instruction: {other:?}"),
        }
        assert!(matches!(iter.next_op(), Some(TypedInstruction::NonStrokeColorDeviceRgb(_))));
        assert!(iter.next_op().is_none());
    }

    #[test]
    fn scn() {
        let input = b"
0.0 scn
1.0 1.0 1.0 /DeviceRgb SCN
";

        let mut iter = TypedIter::new(input);

        match iter.next_op() {
            Some(TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(nums, None))) => {
                assert_eq!(nums.as_slice(), &[Number::from_f32(0.0)]);
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        match iter.next_op() {
            Some(TypedInstruction::StrokeColorNamed(StrokeColorNamed(nums, Some(name)))) => {
                assert_eq!(nums.as_slice(), &[Number::from_f32(1.0), Number::from_f32(1.0), Number::from_f32(1.0)]);
                assert_eq!(name.as_ref(), b"DeviceRgb");
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        assert!(iter.next_op().is_none());
    }

    #[test]
    fn dp() {
        let input = b"/Attribute<</ShowCenterPoint false >> DP";

        let mut iter = TypedIter::new(input);

        match iter.next_op() {
            Some(TypedInstruction::MarkedContentPointWithProperties(MarkedContentPointWithProperties(name, object))) => {
                assert_eq!(name.as_ref(), b"Attribute");
                assert_eq!(object, &Object::Dict(Dict::from_bytes(b"<</ShowCenterPoint false >>").unwrap()));
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        assert!(iter.next_op().is_none());
    }

    #[test]
    fn bdc_with_dict() {
        let input = b"/Span << /MCID 0 /Alt (Alt)>> BDC EMC";

        let mut iter = TypedIter::new(input);

        match iter.next_op() {
            Some(TypedInstruction::BeginMarkedContentWithProperties(BeginMarkedContentWithProperties(name, object))) => {
                assert_eq!(name.as_ref(), b"Span");
                assert_eq!(object, &Object::Dict(Dict::from_bytes(b"<< /MCID 0 /Alt (Alt)>>").unwrap()));
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        assert!(matches!(iter.next_op(), Some(TypedInstruction::EndMarkedContent(EndMarkedContent))));
        assert!(iter.next_op().is_none());
    }

    #[test]
    fn bdc_with_name() {
        let input = b"/Span /Name BDC EMC";

        let mut iter = TypedIter::new(input);

        match iter.next_op() {
            Some(TypedInstruction::BeginMarkedContentWithProperties(BeginMarkedContentWithProperties(name, object))) => {
                assert_eq!(name.as_ref(), b"Span");
                assert_eq!(object, &Object::Name(Name::new_unescaped(b"Name")));
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        assert!(matches!(iter.next_op(), Some(TypedInstruction::EndMarkedContent(EndMarkedContent))));
        assert!(iter.next_op().is_none());
    }
}
