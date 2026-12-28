# Windows

How the Windows version is built and tested from Linux, without a Windows computer. Checked on 2026-12-28.

## Every day

Needs Docker, and nothing else on the machine.

```
windows/cargo.sh                                                     every test, for Windows
windows/cargo.sh test -p wt-invite                                   one crate; any cargo command works
windows/cargo.sh clippy --workspace --all-targets -- -D warnings     warnings in the code that only Windows builds
windows/cargo.sh build --release                                     .exe files, in target/windows/x86_64-pc-windows-gnu/release/
```

- The first time makes the image `stremiowt-windows`: about 8 minutes and 4.3 GB. Then every test takes 20 s when nothing changed, and
  about 2 minutes from an empty cache.
- What cargo downloads stays in the volume `stremiowt-windows-cargo`, what it builds in `target/windows`.
- The source is read-only in there. When dependencies change, run any cargo command outside first, to update `Cargo.lock`.
- It uses two processors only while the original `stremiowt` is running, so as not to disturb a film.
- To remove it all: `docker image rm stremiowt-windows; docker volume rm stremiowt-windows-cargo; rm -r target/windows`.

## What passing there means

[Wine](https://www.winehq.org) runs Windows programs on Linux. It is not Windows.

- **Shown:** the code builds for Windows, and our own logic works through Windows calls: files, sockets, processes, addresses.
- **Shown with the real `cloudflared.exe`:** it gives an address, and it ends when our program is killed. Under Wine it only runs with
  `TUNNEL_TRANSPORT_PROTOCOL=http2`, because Wine 10 lacks a UDP call it makes (`wsaioctl: winapi error #10045`). Windows has that call.
- **Not run there:** the comparison of the relay with the original (`wt-relay/tests/conformance.rs`) and the checks of whom we contact
  (`wt-privacy`), which are for Linux only. The second read the Windows code too, but nobody has recorded what the program contacts there.
- **Cannot be shown:** the firewall's question, SmartScreen, an antivirus, the installer on a clean PC, smooth playback, sound and camera. Those
  wait for a borrowed Windows PC, before a release.

## MinGW or Microsoft's tools

| | MinGW (`x86_64-pc-windows-gnu`), **chosen** | `cargo-xwin` (`x86_64-pc-windows-msvc`) |
|---|---|---|
| Needs | Debian packages | Microsoft's SDK, downloaded after accepting its licence |
| In Rust | tier 1, but nobody in particular looks after it, and it [may be demoted](https://github.com/rust-lang/rfcs/pull/3771) | tier 1, what most Windows programs use |
| The `.exe` | needs only DLLs that are part of Windows | the same, if built with `+crt-static` |
| Libraries made with Microsoft's tools | only through a DLL: a window with WebView2 means shipping `WebView2Loader.dll` | can go inside the `.exe` |

Nobody has to install a runtime with either. Our code does not depend on the choice, so a release can still be built with Microsoft's tools, on GitHub's
machines for instance. The reason to do so would be a library that only comes for them; check that first when voice and camera are added.

## What is different on Windows

- `cloudflared` ends with us through a job object, not `setpriv` (`wt-invite/src/tunnel/windows.rs`).
- Programs we start get our open sockets unless told otherwise. Rust says so for listeners, not for the connections they accept: any code that
  accepts connections has to do what `keep_from_programs` does in `wt-relay`. iroh (`wt-direct`) accepts none, and the sockets it opens are already kept.
- The workspace forbids `unsafe`, so Windows calls go through crates that wrap them: `win32job`, `netdev`, `socket2`.
