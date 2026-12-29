# fwcd/tree-sitter-kotlin, vendored

| | |
| --- | --- |
| Source | <https://github.com/fwcd/tree-sitter-kotlin> |
| Version | `main` after 0.3.8, commit `d6af96d2e23ef0a8ff5ab512864378cf08fba311` of 31 October 2026 |
| Licence | MIT (`LICENSE`) |

`grammar.js`, the C sources and the licence texts are unchanged copies. `Cargo.toml`, `build.rs` and
`bindings/rust/lib.rs` are ours: they only link the archive in `lib/` for `wasm32-wasip2`, so that
building the parser needs no C compiler for WebAssembly. Native builds, such as `cargo test`,
compile the C sources.

To build `lib/libtree_sitter_kotlin.a` again, with zig 0.17.1 (`pip install ziglang==0.17.1`), run in
this folder:

```bash
for f in parser scanner; do
  python -m ziglang cc --target=wasm32-wasi -std=c11 -O2 -g0 -fno-sanitize=undefined \
    -mbulk-memory -fvisibility=hidden -Isrc -c src/$f.c -o $f.o
done
python -m ziglang ar rcsD lib/libtree_sitter_kotlin.a parser.o scanner.o
```

`patches/tree-sitter/lib/libtree_sitter.a` is the runtime of the same folder's sources, built the
same way:

```bash
python -m ziglang cc --target=wasm32-wasi -std=c11 -O2 -g0 -fno-sanitize=undefined -mbulk-memory \
  -fvisibility=hidden -DNDEBUG -D_POSIX_C_SOURCE=200112L -D_DEFAULT_SOURCE \
  -Iinclude -Isrc -Isrc/wasm -c src/lib.c -o lib.o
python -m ziglang ar rcsD lib/libtree_sitter.a lib.o
```

`-fno-sanitize=undefined` matters: zig otherwise adds checks to every operation, and a dense file
then needs more fuel than the engine gives for a file that is added or deleted.
