# openh264-sys2, without OpenH264

The Rust part of [openh264-sys2](https://github.com/ralfbiedert/openh264-rs) 0.9.10 (commit 8c6f1cc) by Ralf Biedert, BSD-2-Clause, which
`crates/wt-call/Cargo.toml` puts in place of the published one. It has none of the C++ and builds nothing. [Why](../../docs/adr/linux-cameras-with-ciscos-codec.md).

- `src/generated`, `src/error.rs` and `src/blobs` are as published. The types come from Cisco's header files: `LICENSE`.
- `src/lib.rs` is shorter. `DynamicAPI::from_source()` loads the file named with `use_file()`, if its SHA-256 is in `src/blobs`.
  Otherwise no encoder or decoder can be created, which the library above reports as any other failure.

For a newer version, take those files again, and compare the `API` trait in `src/lib.rs`.
