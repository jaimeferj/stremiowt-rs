# Decisions

What this project has decided, one line each. The page behind a line says what, why and who decided.

- **user**: the user asked for it, and the page quotes them.
- **agent**: an agent chose it and gives its reasons. The user may not have seen it, and can change it.
- **user and agent**: the user asked for it and an agent chose how. The page keeps the two apart.

"Built" is about the branch you are reading. On `main`, "no" can mean that another branch is building it.

## Open for the user

Questions that only the user can answer.

- Should our program use the original author's server for short codes, GIF search and the invite page, or stay without them? ([page](short-codes-and-gifs-off.md))
- Which meeting server may direct connections use: iroh's free ones (its makers say they are for development and testing), one of our own (somebody runs and pays it), or iroh's paid ones? ([page](direct-connections.md))
- Should two of our own programs stay closer together than the original's 2.5 seconds? The agent suggests under half a second; the price is a small jump in the picture now and then. ([page](fast-protocol.md))
- May the test container install WebView2, the browser part that Stremio 5 needs? It comes with Microsoft's licence. ([page](windows-tests-in-wine.md))
- Does it have to work with Stremio 4 on Windows too, or is Stremio 5 enough? ([page](windows.md))
- Which speed goal matters most when two conflict? The agent would put a smooth film and quick reactions first, then memory, then size. ([page](performance.md))

## What holds today

### The project

| Decision | Who decided | Built |
| --- | --- | --- |
| [A new program in Rust, in its own repository, that uses the Stremio app and not Chromium](rust-version.md) | user and agent | partly: rooms, invites and the roulette; the link to Stremio and the program are on other branches |
| [First the original's protocol, then the Stremio app, then everything new](order-of-work.md) | user and agent | partly: the first stage is being compared with the original, the second is being built |
| [The repository is private, the code is MIT, and GPL code stays apart](private-and-mit.md) | agent | yes |
| [Speed and memory are measured first, and improved against numbers](performance.md) | user and agent | no |

### Rooms

| Decision | Who decided | Built |
| --- | --- | --- |
| [It speaks the original's protocol 3.6, odd cases included](same-protocol.md) | user and agent | partly: all on `main`, the comparison of whole rooms is not finished |
| [Everyone in the room can control playback, unless the host keeps it for themselves](guests-control-playback.md) | user and agent | partly: the room does it; the switch comes with the program, on another branch |
| [The host can pass their role to someone else in the room](pass-the-host.md) | user and agent | no |
| [Between our own programs, the same messages travel a faster way](fast-protocol.md) | user and agent | no: being built on the branch `fast-protocol` |

### How people connect

| Decision | Who decided | Built |
| --- | --- | --- |
| [Every host opens their own Cloudflare tunnel](tunnel-per-host.md) | user and agent | yes |
| [Between our own programs, a direct connection when it is possible and the tunnel when it is not](direct-connections.md) | user and agent | no: a test program is being written on the branch `direct` |

### The program

| Decision | Who decided | Built |
| --- | --- | --- |
| [One copy of the program runs, in the foreground, and the panel, the tray and the commands all go through it](one-copy-in-the-foreground.md) | agent | partly |
| [No window: a panel inside Stremio, a tray icon and commands](no-window.md) | agent | no: being built on the branch `app` |
| [It installs and runs next to the original StremioWT](next-to-the-original.md) | user and agent | no: being worked on in the branch `side-by-side` |

### Privacy

| Decision | Who decided | Built |
| --- | --- | --- |
| [No telemetry, and nothing goes to the original author's servers](no-telemetry.md) | user and agent | yes, for what is on `main` |
| [Short codes, GIF search and the invite page are off, and no server is built in](short-codes-and-gifs-off.md) | agent | partly: off on `main`; the settings come with the program, on another branch |

### Windows

| Decision | Who decided | Built |
| --- | --- | --- |
| [It runs on Windows too](windows.md) | user and agent | partly: rooms and invites, under Wine; the link to Stremio and the program are missing |
| [Windows is tested from Linux, in a container with Wine and without a virtual machine](windows-tests-in-wine.md) | user and agent | yes, except with the real Stremio |

### How we work

| Decision | Who decided | Built |
| --- | --- | --- |
| [Every feature has a decision record, and one index says what holds today](decision-records.md) | user and agent | yes |
| [Each part is a crate built on its own branch, on the computer that has CPU to spare](one-crate-per-part.md) | user and agent | yes |
| [Tests run sealed off from the Stremio and the room somebody may be using](tests-in-a-sandbox.md) | user and agent | yes |

## Proposed

Waiting for an answer or for a test.

| Decision | Who decided | Built |
| --- | --- | --- |
| [Our script gets into Stremio's own page through one added script tag](script-in-stremio-page.md) | agent | no: being built on the branch `stremio` |
| [Voice and camera run in a browser page, directly between people, or through the host's computer](voice-and-camera.md) | user and agent | no |

## Replaced

No longer true. Kept to know why things changed.

| Decision | Replaced by |
| --- | --- |

## Adding or changing a decision

1. Before you build a feature, copy [template.md](template.md) on the feature's branch. The file name says the decision, without a number: `no-window.md`.
2. Write "user" only if you can quote the user's own message. Issues, briefs and summaries are mostly written by agents, also when GitHub shows them under the user's name. When in doubt, write "agent".
3. Don't invent reasons or alternatives. If nobody wrote down why, say so.
4. Status is **accepted** (what the project does or will do; "Built" says how far it is), **proposed** (waiting for an answer or a test) or **replaced by** another page.
5. To change a decision, write a new page and mark the old one as replaced. In an old page only change its status, "Built", links, typos, and questions that got an answer.
6. A page says what and why, in less than a screen or two. How it works goes in the other documents in `docs/`, and each links to the other.
7. Leave private things out: names, addresses, room codes.
8. Run `cargo test -p wt-protocol --test adr`. It prints the lines this index is missing.
