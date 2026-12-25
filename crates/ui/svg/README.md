# halopdf-svg

The bounded SVG parser HaloPDF draws its icons and pointer art with.

- `sniff`, `svgz`: whether a file is gzip-compressed SVG, and its text (UTF-8, UTF-16, ISO 8859-1).
- `guard`, `preflight`: the checks on the text before a parser sees it: nesting, entities, attributes.
- `tree` (feature `tree-core`): usvg behind these checks; `tree::draw` (feature `draw`) draws the
  parsed tree with resvg and tiny-skia.

Input is treated as hostile: every size, count and depth is bounded, and a file past a bound is an
error.
