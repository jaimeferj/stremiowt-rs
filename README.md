# stremiowt-rs

Watch Stremio together on Linux or Windows, in your normal Stremio app. This is a Rust version of
[Stremio Watch Together](https://github.com/ilysay/stremio-watch-together) (StremioWT). It speaks the same protocol
(3.6), so friends on StremioWT 4.2.x for Windows, Mac, Linux or Android can share a room with you.

**Try it, but keep the original at hand.** The program can be [installed](#install), and hosting and joining work with the real Stremio
app for Linux in our tests. Nobody has watched a whole film with a friend over the Internet with it yet.

- [docs/PROTOCOL.md](docs/PROTOCOL.md): what goes over the wire
- [docs/VERTICALS.md](docs/VERTICALS.md): how the code is split
- [docs/INTEROP.md](docs/INTEROP.md): how it is tested against the original
- [docs/STREMIO.md](docs/STREMIO.md): how it reaches the Stremio app
- [docs/APP.md](docs/APP.md): the program itself
- [docs/CALLS.md](docs/CALLS.md): talking to each other while you watch
- [docs/SUBTITLES.md](docs/SUBTITLES.md): one person's subtitle for everyone in the room
- [docs/SIDE-BY-SIDE.md](docs/SIDE-BY-SIDE.md): what it uses on a computer that also has StremioWT
- [docs/WINDOWS.md](docs/WINDOWS.md): building and testing for Windows, from Linux
- [docs/PERFORMANCE.md](docs/PERFORMANCE.md): what the program costs the computer, and how that is measured
- [docs/adr](docs/adr/README.md): what has been decided, why and by whom

## What it contacts

No telemetry, no install id, no bug reports, no updater. Nothing is sent to the original author's servers: their addresses
are not in the code, and tests fail if one appears.

These are all the outside services. Each of them sees your IP address, as any server does.

| Service | When | What it gets |
|---|---|---|
| `github.com`, which redirects to `release-assets.githubusercontent.com` | the first time you host a room over the Internet, if `cloudflared` is not in the data folder | a request for Cloudflare's tunnel program |
| `*.trycloudflare.com` | while you host over the Internet, or are in such a room | everything in the room passes through Cloudflare: names, chat, ratings, what you watch and where you are in it, stream addresses, and the text of [a subtitle that someone shares](docs/SUBTITLES.md), if others do not have it |
| `*.argotunnel.com` | while you host over the Internet; `cloudflared` contacts it | the same, from the host's side |
| `sentry.io` | when `cloudflared` fails; it has no option against it | Cloudflare's own error report about `cloudflared` |
| `*.relay.n0.iroh.link` | while you host over the Internet, or are in the room of someone who uses this program too, and once when you join a call. "Always use the tunnel" turns it off | that you and the others connect, when, and how much you send until there is a direct way; it cannot read it. They are [iroh](https://www.iroh.computer)'s free servers |
| `dns.iroh.link` | while you host over the Internet, and when you join with a short code. `"shortCodes": false` in the [settings](docs/APP.md#settings) turns it off | the room's invite, encrypted with a key made from the short code, which it does not get. It learns that you and the others looked for the same thing, and when. It is one of iroh's free public servers, which are "for development and hobby use only" and may be down or refuse us. Then the long code still works |
| `ciscobinary.openh264.org` | on Linux, when you press the button in the panel that downloads a video codec for the cameras | a request for Cisco's codec |
| `v3-cinemeta.strem.io`, which redirects to `cinemeta-catalogs.strem.io` | when the roulette is used, or a film is looked up for the room's list; Stremio's page asks it too | which genres, years and films, and what you type in that search. It is Stremio's catalogue |
| `*.metahub.space` | when the roulette or the room's list shows a film's poster; Stremio's page loads it | which film. It is where Stremio's catalogue keeps its posters |
| `*.giphy.com`, `*.tenor.com` | when a GIF is shown in the chat; Stremio's page loads it | which GIF |
| `www.youtube.com` | when you ask for a trailer; it opens in your browser | which trailer |
| `web.stremio.com` | when Stremio opens. It is the page Stremio always shows, with or without this program | what it gets from any Stremio |
| `*.stremio.com` | never by itself: a message names its download page | |

- **A picture with an address anywhere else is not loaded**, whoever in the room sent it. Where those services themselves may send
  a request on to is not checked. A film that someone opens for the room does come from wherever its stream is.
- **On a local network** there is no tunnel: guests talk to the host directly.
- **Direct connections** are made between two of our programs when their networks allow it. What you say then does not pass through
  Cloudflare, but host and guest see each other's IP address. "Always use the tunnel", in the icon's menu, turns them off and hides the
  host's address from the guests. Cloudflare still tells the host's computer theirs: see [docs/DIRECT.md](docs/DIRECT.md).
- **Calls** go directly between the people in them, or through the host's computer and its tunnel, and only those people can hear them. The people in
  a call see each other's IP address, unless "Always use the tunnel" is on.
- **A short code is as good as the invite**: whoever has it can come in. Each room gets a new one, and it stops working when the room
  closes. How it is kept, and what somebody without it can find out, is in
  [the decision](docs/adr/short-codes-in-irohs-lookup.md).
- **GIF search is off.** It needs a server, none is built in, and without one it sends nothing. If you set one, it gets what you type.
- What Stremio and its add-ons contact is up to them.

`crates/wt-privacy` checks this with `cargo test`: it reads the code we ship, and runs a host and a guest without a network
to see whom they try to reach. That part needs Linux, `bwrap` and `strace`. Two more recordings
have commands of their own: our script inside the page of the real Stremio, and the program for Windows, under Wine. See
[the decision](docs/adr/no-telemetry.md).

## Install

**[Download it](https://github.com/jaimeferj/stremiowt-rs/releases)** for Linux or Windows. Unpack everything and follow the `README.txt` inside.
You can keep the original StremioWT installed. On Linux, here is [how to try both at once](docs/SIDE-BY-SIDE.md#to-try-it-yourself).

- **On Linux** you need the [Stremio app from Flathub](https://flathub.org/apps/com.stremio.Stremio), and Ubuntu 22.04 or a system as new. In a terminal
  in the unpacked folder, `./stremiowt-rs install` puts it into your home, without `sudo`. It is then in the menu of your desktop as "Watch Together
  (stremiowt-rs)". If it is not there, or the command is not found, log out and in again: some systems only look into `~/.local/bin` if it was there at
  login.
- **On Windows** you need [Stremio 5](https://www.stremio.com/downloads). Close Stremio first, then open `stremiowt-rs.exe`. Windows may warn you because it is unsigned.
  `.\stremiowt-rs.exe install`, in a terminal, puts it in the Start menu.
- **To talk to each other** choose **Voice call** in the panel. Both downloads include `stremiowt-rs-call`; keep it next to the main program. Everybody
  who wants to talk needs it, and so does whoever opens the room. Without it everything else works.
- **To see each other**, the program uses [the video codec of your graphics card](docs/adr/linux-cameras-in-the-graphics-card.md). On Linux that needs the
  card's video driver, for Intel on Ubuntu and Debian the package `intel-media-va-driver`. Without it, the panel offers
  [a codec from Cisco](docs/adr/linux-cameras-with-ciscos-codec.md) the first time you want a camera. On Windows a camera needs a graphics card with H.264.
  The pictures are inside Stremio's window; if they don't show up there, [they can have windows of their own](docs/CALLS.md#in-windows-of-their-own).
  Cameras are new: nobody has tried a real one with the downloaded Linux program, or seen a picture on a real Windows computer yet.
- **A newer version:** the same steps with the new download.
- **To remove it:** `~/.local/bin/stremiowt-rs uninstall`, or Windows' list of installed apps. It shows what goes and asks. Your settings stay, and so does the folder
  where our Stremio kept films to play them, which can be 2 GB. On Linux, `--everything` removes those too.

### From the source

On Linux, with [Rust](https://rustup.rs). The program for calls needs `sudo apt install pkg-config libasound2-dev` on Ubuntu; other systems are in
[docs/CALLS.md](docs/CALLS.md#building-it). Without its line everything but calls works.

```
git clone https://github.com/jaimeferj/stremiowt-rs
cd stremiowt-rs
cargo build --release --manifest-path crates/wt-call/Cargo.toml --target-dir target
cargo run --release -p wt-app -- install
```

For a newer version, `git pull` in that folder and the last two lines again. `windows/cargo.sh build --release -p wt-app` builds `stremiowt-rs.exe` from
Linux, with Docker.

For the Windows call program, use Rust with the MSVC toolchain and Visual Studio C++ Build Tools on Windows. In PowerShell, from the repository root:

```powershell
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --manifest-path crates/wt-call/Cargo.toml
```

Put `crates\wt-call\target\release\stremiowt-rs-call.exe` next to `stremiowt-rs.exe` before installing. If you downloaded the ZIP, just extract both files again.

## Use

```
stremiowt-rs                   open Stremio with the Watch Together panel
stremiowt-rs host              open a room and show its invite
stremiowt-rs join K7MQ2-X9F01  join a friend's room
stremiowt-rs call on           talk to the others in it
```

- Everything is also in the panel inside Stremio, and in the icon near the clock if your desktop shows those.
- **To invite somebody**, give them the short code or the link of your room. The link asks them first, and needs this program installed.
  Friends with the original StremioWT need the long code, `WT-…`, which is in the panel too.
- **The first room over the Internet** downloads Cloudflare's `cloudflared` once. The address of a room can take a few minutes to
  work; you are told when friends can get in. `host --lan` opens one for your own network only.
- **Your name** in the room is your first name, as your computer knows it. Type another one in the panel, or use `--name`; it is kept.
- **Whoever has the invite can get in.** Give it only to those you want there.
- **Everybody can pause and skip** until you, as the host, switch on "Host controls": in the panel, near the clock, or with
  `stremiowt-rs controls on`.
- **Talk to each other** with "Voice call" in the panel. Choose your microphone below its switch. It stays off until you turn it on.
  Use headphones. Calls need the second program,
  `stremiowt-rs-call`: see [docs/CALLS.md](docs/CALLS.md).
- **Someone else can be the host**: "Make host" next to their name in the panel. They have to accept, and they need this program, not the
  original. The room stays on your computer and still ends when you leave it.
- **A Stremio you already have open** stays open, and ours opens next to it. Both have the same library and settings, and what you change
  in one can get lost when the other saves, so it is better to close one.
- Leave with `stremiowt-rs leave`, and end the program with Ctrl+C or `stremiowt-rs quit`. The room ends with it. Stremio stays open;
  close it before you start again.

## If something goes wrong

Note the time, what you tried and whether you opened the room or joined it. Run `stremiowt-rs logs` (on Windows,
`.\stremiowt-rs.exe logs` in the unpacked folder). It prints the two paths without starting Stremio. You can also look in:

- Linux: `~/.local/share/stremiowt-rs/`, or `$XDG_DATA_HOME/stremiowt-rs/` if set.
- Windows: `%LOCALAPPDATA%\stremiowt-rs\`.

Use `stremiowt-rs.log` for the latest run. If you restarted once, use `stremiowt-rs.previous.log` **before starting again**.
Look for the lines around the problem. The times are in UTC. [How to read the log](docs/APP.md#local-logs).

The app does not upload the logs or put them in chat. If you report a bug, share only the relevant lines after checking
for names, addresses, invites, file paths and anything else private. Do not post the whole file or the output of `status`.

## Build

```
cargo test --workspace
windows/cargo.sh            the same for Windows, in a container
./check                     what else we run before a change goes in: docs/TESTS.md
```

## Licence

MIT. It includes code ported from StremioWT, (c) 2026 ilyasb2; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
