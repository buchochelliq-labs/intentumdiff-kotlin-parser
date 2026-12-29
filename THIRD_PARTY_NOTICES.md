# Third-party notices

This repository vendors patched third-party crates under `patches/` (build-script
stabilization; see each directory's own license file): the base build chain
(`quote`, `serde_core`, `serde_json`, `zmij`, `wit-bindgen-rust-macro`, `tree-sitter`)
and, where present, this language's grammar crate(s):

- `tree-sitter-kotlin`: [fwcd/tree-sitter-kotlin](https://github.com/fwcd/tree-sitter-kotlin), commit
  `d6af96d2e23ef0a8ff5ab512864378cf08fba311`. MIT; the text is in `patches/tree-sitter-kotlin/LICENSE`.

All other dependencies are consumed unmodified from crates.io under their declared licenses.
