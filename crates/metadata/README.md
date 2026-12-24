# halopdf-metadata

Byte-preserving edits of the Exif and XMP blocks a picture carries. Every byte that is not edited
stays as it was. It has no dependencies.

| Function in `edit` | Purpose |
|---|---|
| `upright_exif`, `upright_xmp` | Orientation set to 1, for pixels that were turned upright. |
| `exif_with_resolution`, `xmp_with_resolution` | The resolution set: in place, malformed entries removed, or appended when missing. |
| `export_exif`, `export_xmp` | Both of these, and the thumbnail of the source image dropped. |
| `exif_orientation`, `exif_resolution`, `xmp_resolution`, `photoshop_resolution`, `resolution` | The same values read with the editors' strict rules. |

No input panics: proptests feed random bytes and text to the readers and editors.

## Sources

CIPA DC-008 (Exif 2.32), TIFF 6.0, ISO 16684-1 and the Adobe XMP Specification. From LightCraft
(`lightcraft-meta`).
