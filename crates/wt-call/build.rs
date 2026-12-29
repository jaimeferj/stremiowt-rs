//! What Windows shows for this program where it asks about the network and the camera: the icon and the name.

use std::{env, io};

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../wt-app/windows/stremiowt-rs.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set_icon("../wt-app/windows/stremiowt-rs.ico")
        .set("ProductName", "Watch Together (stremiowt-rs)")
        .set("FileDescription", "Watch Together calls (stremiowt-rs)")
        .compile()
}
