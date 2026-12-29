# intentumdiff-kotlin-parser

[![CI](https://github.com/buchochelliq-labs/intentumdiff-kotlin-parser/actions/workflows/ci.yml/badge.svg)](https://github.com/buchochelliq-labs/intentumdiff-kotlin-parser/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust 1.95](https://img.shields.io/badge/rust-1.95-orange.svg)](https://www.rust-lang.org/)

The **kotlin parser plugin** for IntentumDiff — a Wasm component (WASI p2, Component Model)
implementing the `intentdiff:plugin` parser interface: it emits a deterministic
`SemanticNode` tree for kotlin sources.

## Build

```bash
cargo build --release --target wasm32-wasip2
```

Toolchain: Rust 1.93.0 (pinned in CI). Tests: `cargo test`.

CI is a thin caller of the reusable `parser-ci.yml` owned by
[intentumdiff-plugin-sdk](https://github.com/buchochelliq-labs/intentumdiff-plugin-sdk) —
parser-CI fixes happen once there, not per parser repo. The `.claude/skills/` copies are
stamped from the SDK master; edits belong there.

## Grammar

[fwcd/tree-sitter-kotlin](https://github.com/fwcd/tree-sitter-kotlin), vendored in
`patches/tree-sitter-kotlin` with a note on how to build its WebAssembly archive again. A file with
syntax that the grammar cannot read gives a tree in which every
unread place is an `ERROR` node, so the engine knows that it has not seen all of the file.

`src/project.rs` gives the grammar's tree the names that the engine knows. `src/syntax.rs` holds the
parts that name no Kotlin node.

## Provenance

Migrated files-only (no history) from the IntentumDiff monorepo
(`buchochelliq-labs/intentumdiff`), which remains the archive of record.

License: MIT.
