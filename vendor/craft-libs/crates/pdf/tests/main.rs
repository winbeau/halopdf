//! Integration tests, built into the library's own test executable.

mod cancellation;
mod contracts;
#[path = "cos/main.rs"]
mod cos;
#[path = "crypt/main.rs"]
mod crypt;
#[path = "filters/main.rs"]
mod filters;
mod interpretation;
mod knockout;
mod knockout_backdrop;
mod plates;
mod testing_pdf;
mod upstream_compatibility;
mod upstream_raster;
