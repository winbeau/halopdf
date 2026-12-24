# craft-csv

`push_field(out, field, delim)` writes one field of delimited text (CSV, TSV and their relatives): as it is, or in
double quotes when it holds the delimiter, a quote or a line break. No `unsafe`, no dependencies.

Moved from GridCraft: the quoting of the writer in `crates/xlsx/src/csv.rs`, at `5cf52c5f`. The reader, the detection
of encodings and delimiters, and the SYLK reader were removed: HaloPDF only writes.
