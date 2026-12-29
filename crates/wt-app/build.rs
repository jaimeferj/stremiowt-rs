//! What Windows reads in the file of the program: its icon, its name, and how to start it.

use std::{env, io};

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=windows");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    // Also for the examples and tests, which use the same parts of Windows.
    winresource::WindowsResource::new()
        .set_icon("windows/stremiowt-rs.ico")
        .set_manifest_file("windows/stremiowt-rs.manifest")
        .set("ProductName", "Watch Together (stremiowt-rs)")
        .set("FileDescription", "Watch Together (stremiowt-rs)")
        .compile()
}
