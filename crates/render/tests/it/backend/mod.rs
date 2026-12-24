//! The reader and the page raster the renderer is built on (`halopdf_render::reader`, `page_raster`), called directly. From
//! craft-pdf.

mod cancellation;
mod contracts;
mod flate_page;
mod interpretation;
mod knockout;
mod knockout_backdrop;
mod plates;
mod upstream_compatibility;
mod upstream_raster;
