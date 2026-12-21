//! What a print job asks the printer driver for.

use halopdf_engine::print::{self, Raster};

/// #5806: grayscale with Print as image sends grey pictures, so the driver isn't asked for
/// grayscale, which Microsoft Print to PDF keeps no setting for and the job was refused.
#[test]
fn grey_pictures_dont_ask_the_driver_for_grayscale() {
    let grey = Raster { dpi: 300.0, grayscale: true, colour: None };
    let colour = Raster { dpi: 300.0, grayscale: false, colour: None };
    assert!(print::driver_needs_grayscale(true, None), "vector pages: the driver makes them grey");
    assert!(!print::driver_needs_grayscale(true, Some(&grey)), "grey pictures: nothing for the driver to do");
    assert!(print::driver_needs_grayscale(true, Some(&colour)), "colour pictures still need the driver");
    assert!(!print::driver_needs_grayscale(false, None));
    assert!(!print::driver_needs_grayscale(false, Some(&grey)));
}
