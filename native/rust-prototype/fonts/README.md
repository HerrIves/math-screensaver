# Bundled UI fonts

These are byte-identical copies from the locked epaint 0.27.2 crates.io
archive (SHA-256 b381f8b149657a4acf837095351839f32cd5c4aec1817fc4df84e18d76334176).
No font download or installation occurs at runtime.

- Hack-Regular.ttf: 309408 bytes, SHA-256 15f55cc0c85a2988d2b4b3a8cdb5d77fdfbaf319e1bb5309d725db9818fb7125; license in Hack-Regular.txt.
- Ubuntu-Light.ttf: 361676 bytes, SHA-256 80307b8da7649aa4ee4d484b232140e3ce1ec0ca093073d3c53c8f5a5ced7a70; license in UFL.txt.

Both font files retain their original internal names and metadata. No emoji
font is bundled. Custom collection names retain their full Unicode text in
storage and exports; some characters not covered by the two fonts may render
with a replacement glyph. Ubuntu remains primary for proportional UI and
Hack for monospace. Hack is the proportional fallback for math prime (′),
previously missing, and for glyphs otherwise unavailable in Ubuntu.
