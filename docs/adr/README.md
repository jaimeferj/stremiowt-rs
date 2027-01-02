# Decisions

What this project has decided, one line each. The page behind a line says what, why and who decided.

- **user**: the user asked for it, and the page quotes them.
- **agent**: an agent chose it and gives its reasons. The user may not have seen it, and can change it.
- **user and agent**: the user asked for it and an agent chose how. The page keeps the two apart.

"Built" is about the branch you are reading. On `main`, "no" can mean that another branch is building it.

## Open for the user

Questions that only the user can answer.

None at the moment.

## What holds today

### The project

| Decision | Who decided | Built |
| --- | --- | --- |
| [A new program in Rust, in its own repository, that uses the Stremio app and not Chromium](rust-version.md) | user and agent | yes, on Linux: the program itself, tried with the real Stremio app in a sandbox, not yet with a film and friends |
| [First the original's protocol, then the Stremio app, then everything new](order-of-work.md) | user and agent | partly: the first stage passes its comparison with the original; of the second, the link to Stremio and the program are there on Linux, and nobody has watched a film with friends in it yet |
| [Measure typical messages in seconds instead of timing a whole film](message-costs.md) | user and agent | yes: the size has a limit, and one quick command shows what each message costs |
| [The repository is public, the code is MIT, and GPL code stays apart](public-repository.md) | user and agent | yes |
| [GitHub builds the programs to download, when a version gets its tag](downloads-from-github.md) | user and agent | yes, voice and cameras on both systems; with 0.3.0 two people, one on Windows and one on Linux, saw each other |
| [On Linux, cameras use the graphics card's own codec first, and Cisco's only without it](linux-cameras-in-the-graphics-card.md) | user and agent | yes, tried with a made-up picture on one Intel card, not with a real camera |
| [On Linux, cameras use Cisco's ready-made codec, which each person downloads by pressing a button](linux-cameras-with-ciscos-codec.md) | user and agent | yes |
| [The released program is optimized as a whole, and an error in one connection does not end the room](optimized-as-a-whole.md) | agent | yes |

### Rooms

| Decision | Who decided | Built |
| --- | --- | --- |
| [It speaks the original's protocol 3.6, odd cases included](same-protocol.md) | user and agent | yes, and compared in whole rooms with the original's code built for Linux |
| [Everyone in the room can control playback, unless the host keeps it for themselves](guests-control-playback.md) | user and agent | partly: the room does it, also between ours and the original's, with the switch off, on and changed during a session; the switch is in the panel, the tray and the commands, on Linux |
| [The host can pass their role to someone else in the room](pass-the-host.md) | user and agent | partly: the role can be passed, tried in the middle of a film with two real Stremio apps in a sandbox, on Linux and between Linux and the Windows program in Wine; the room cannot move |
| [Between our own programs, the same messages travel a faster way](fast-protocol.md) | user and agent | yes, but a whole film through a real tunnel is not proved yet |
| [Start together on the relay’s clock and meet at the person behind](stay-close.md) | user and agent | yes, tried with simulated players only; not yet with the real Stremio app |
| [With no acknowledgements, protect a guest’s action for 1.5 seconds](own-action-counts.md) | agent | yes, tried with simulated players only; not yet with the real Stremio app |
| [Everybody in the room can start the roulette, and add series as well as films](roulette-together.md) | user and agent | yes |
| [One person's subtitle can be used for everyone, from each one's own list if it is there](share-the-subtitle.md) | user and agent | yes, on Linux; seen between two real Stremio apps in a sandbox, and in rooms with the original |
| [After a stall, mpv too loads a reserve while the others wait](reserve-after-a-stall.md) | agent | yes, with a model of mpv |
| [While everyone waits for the host's own video, the host says that the film is paused](paused-while-the-host-loads.md) | agent | yes, in rooms with a model of Stremio's page |

### How people connect

| Decision | Who decided | Built |
| --- | --- | --- |
| [Every host opens their own Cloudflare tunnel](tunnel-per-host.md) | user and agent | yes |
| [Between our own programs, a direct connection when it is possible and the tunnel when it is not](direct-connections.md) | user and agent | yes, on Windows tried only under Wine |
| [A guest who came directly reaches the relay of the call over that same connection, and through the tunnel if that fails](call-over-the-direct-connection.md) | user and agent | yes, tried on one computer, not yet between two networks |
| [A room has a short code and a link, and iroh's public lookup keeps what they lead to](short-codes-in-irohs-lookup.md) | user and agent | yes, on Windows tried only under Wine |

### The program

| Decision | Who decided | Built |
| --- | --- | --- |
| [No window: a panel inside Stremio, a tray icon and commands](no-window.md) | agent | yes, on Linux |
| [It installs and runs next to the original StremioWT](next-to-the-original.md) | user and agent | partly: on Linux, both can be installed and removed next to each other, and have a room each at the same time, tried in a sandbox; on Windows, both can be installed and removed next to each other, but only one of them can have Stremio at a time, tried under Wine |
| [On Linux, the program is one file that installs and removes itself, and films and settings stay unless everything has to go](uninstall-keeps-films-and-settings.md) | user and agent | yes, on Linux |
| [Our script gets into Stremio's own page through one added script tag](script-in-stremio-page.md) | agent | yes, on Linux |
| [Our program opens a Stremio of its own, next to any other](own-stremio-next-to-others.md) | agent | yes, on Linux, and tried with the real Stremio app in a sandbox |
| [One copy of the program runs, in the foreground, and the panel, the tray and the commands all go through it](one-copy-in-the-foreground.md) | agent | yes, on Linux; tried with the real Stremio app in a sandbox, without the Internet |
| [The current and previous runs have local logs, not messages in the room](local-room-logs.md) | user and agent | yes, tested on Linux with a stand-in for Stremio |
| [Without a name of your own, the room sees your first name](default-name.md) | agent | yes, on Linux |
| [If our program dies, the film goes on without us](film-goes-on-if-we-die.md) | agent | yes, on Linux |
| [The screen stays on while a film plays, and for one minute after it stops](screen-on-while-a-film-plays.md) | agent | yes, on Linux; tried in a sandbox with GNOME's own service, not on a real desktop |
| [The program has five looks, Front row is the first one, and each person chooses their own](five-looks.md) | user and agent | yes: tried in Stremio's own page with both kinds of browser, without Stremio and with no real film behind it |
| [The room's line at the top of Stremio is a small tab with three dots, and a click opens it](small-line-at-the-top.md) | user and agent | yes, on Linux; tried in Stremio's own page without Stremio |
| [Move and resize each picture and hide your own without turning the camera off](camera-pictures.md) | user and agent | yes, on Linux; tried with made-up cameras, on virtual screens and in GNOME 50.1 in a container, not on a real desktop |
| [The cameras are inside Stremio's window, not in windows of their own](cameras-in-stremio.md) | user and agent | yes, tried on Linux in a sandbox with Stremio and made-up cameras, and with 0.3.0 two people, one on Windows and one on Linux, saw each other |
| [The cameras are only inside Stremio, and the windows of their own are gone](cameras-only-in-stremio.md) | agent | yes |
| [Closing your own picture stops the camera, hiding it does not](hide-or-stop.md) | agent | yes, on Linux; tried with made-up cameras and screens, not on a real desktop |
| [Cameras are small faces that people can crop, with a line only while somebody talks](small-cameras.md) | user and agent | yes: tried with made-up cameras in both kinds of browser, not with a real call |
| [You can choose the microphone for the call](choose-the-microphone.md) | user and agent | yes, on PipeWire and Windows; tried with made-up microphones on Linux |
| [You can turn each person in the call down](turn-each-person-down.md) | user and agent | yes, tried with made-up sounds and people |
| ["Advanced" in the panel shows what the call really sends and receives, once a second while it is open](live-numbers.md) | user and agent | yes, tried with made-up numbers, and on Linux in a call of two programs with made-up pictures |
| [The panel shows the ping to each other person in the room while it is open](ping-in-the-room.md) | user and agent | yes, tried with stand-ins for the room and for Stremio's page, not yet between two real computers |
| [The roulette is the last part of the panel, and closed until somebody opens it](roulette-at-the-bottom.md) | user and agent | yes, tried in Stremio's own page with made-up people, not in the Stremio app |
| [Our panel keeps its own text sizes, follows the window, and anybody can make it wider or its text larger](panel-fits-and-grows.md) | agent | yes |
| [Voice and camera run in our own program, without a browser](voice-without-a-browser.md) | user and agent | partly: voice and cameras on Linux and Windows; our own tests on Windows are only for voice and a missing video encoder, but with 0.3.0 two people, one on Windows and one on Linux, saw each other |
| [On a slow connection, give speech priority over the camera](call-quality.md) | user and agent | yes, tried in containers on one computer, not on a real slow connection or next to a film or a torrent |
| [While the connection is full the camera waits, and comes back by itself](camera-waits-for-the-connection.md) | agent | yes, tried on a made-up line and in one call with v0.2.0 in a container, not on a real slow connection |
| [The camera opens again when its settings ask it for something else](camera-opens-again.md) | agent | yes, tried with made-up pictures, not with a real camera |
| [Camera tuning is local to each Linux or Windows computer](camera-tuning.md) | user and agent | yes, tried with made-up pictures on Linux and one Intel card; with 0.3.0 two people, one on Windows and one on Linux, saw each other |

### Privacy

| Decision | Who decided | Built |
| --- | --- | --- |
| [GIF search and the invite page are off, and no server is built in for them](gif-search-and-invite-page-off.md) | user and agent | yes |
| [No telemetry, and nothing goes to the original author's servers](no-telemetry.md) | user and agent | yes, on Linux; for Windows, under Wine only |

### Windows

| Decision | Who decided | Built |
| --- | --- | --- |
| [Windows uses its own H.264 encoder and decoder for calls](windows-calls.md) | user and agent | yes, tested with made-up sound in both directions and without a video encoder; with 0.3.0 two people, one on Windows and one on Linux, saw each other |
| [On Windows it is the same program, with a named pipe, an icon near the clock and no window of its own](windows-program.md) | agent | yes, tried under Wine only |
| [On Windows too, the program is one file that installs and removes itself](windows-install.md) | agent | yes, tests under Wine and a Windows check of installation, help, version, voice and removal |
| [It runs on Windows too](windows.md) | user and agent | yes, tried under Wine only |
| [Windows is tested from Linux, in a container with Wine and without a virtual machine](windows-tests-in-wine.md) | user and agent | yes |
| [The Windows tests can also run the real Stremio 5, as a step of its own](windows-real-stremio.md) | user and agent | yes |
| [On Windows, our script gets into Stremio's page through a debugging port with a random number](windows-debugging-port.md) | agent | yes, tried under Wine only |

### How we work

| Decision | Who decided | Built |
| --- | --- | --- |
| [Every feature has a decision record, and one index says what holds today](decision-records.md) | user and agent | yes |
| [Each part is a crate built on its own branch, on the computer that has CPU to spare](one-crate-per-part.md) | user and agent | yes |
| [Tests run sealed off from the Stremio and the room somebody may be using](tests-in-a-sandbox.md) | user and agent | yes |
| [Observe both ends of a release call together and keep different measurements apart](measure-calls-once.md) | agent | yes, local Linux checks with synthetic speech and pictures |
| [Most tests are small, whole rooms run on a made-up clock, and the real Stremio is tested only for a release](real-stremio-only-for-a-release.md) | user and agent | partly: everything but the small films of the Windows scripts |
| [Two local builds may run together, but a measurement gets the computer to itself](two-local-builds.md) | agent | yes, verified with isolated queues and separate checkouts |
| [Use stand-ins while editing and run the full check on the ready pull request](stand-ins-while-editing.md) | user and agent | partly: the commands and guidance are in place, not every test uses a made-up clock |
| [Every change is measured on the network, and one that costs more than its limit does not pass](network-limits.md) | user and agent | yes, and it has run on GitHub |
| [The network is measured, and the downloads are tried, only for a change that can alter what they show](fewer-runs-for-a-pull-request.md) | user and agent | yes |
| [Start the longest checks first and share the builds they use](start-the-longest-checks-first.md) | user and agent | yes, 118 seconds for the median full Check with warm caches |
| [The tests that run the original's code run only when somebody asks](original-only-when-asked.md) | user and agent | yes, in `check` and in the workflow With the original |
| [Integration tests run for a release, when their own part changes or when somebody asks, and one command runs a release's](integration-tests-for-a-release.md) | user and agent | yes: `./check release`, the workflow Integration, and the tests with [a stand-in for Stremio](stand-in-for-stremio.md) |
| [What Stremio's page looks like is tested in a browser without a window, with a stand-in for Stremio around it](stand-in-for-stremio.md) | agent | yes: the cameras, the volume of each person in the call, a page loaded again in the middle of a room, one person's subtitle for everyone, the chat, the role of the host, and leaving |
| [How our panel looks is tested inside Stremio's own page, in both kinds of browser, without starting Stremio](real-page-for-the-look.md) | user and agent | yes |
| [GitHub's checks wait until a pull request is ready](checks-wait-until-ready.md) | user and agent | yes |

## Proposed

Waiting for an answer or for a test.

None at the moment.

## Replaced

No longer true. Kept to know why things changed.

| Decision | Replaced by |
| --- | --- |
| [While you work, only what you changed is compiled and tested, and everything runs once it is ready](quick-checks-while-you-work.md) | [Aim for a tenfold shorter wait from an edit to a test result](ten-times-faster-edits.md) |
| [Aim for a tenfold shorter wait from an edit to a test result](ten-times-faster-edits.md) | [Use stand-ins while editing and run the full check on the ready pull request](stand-ins-while-editing.md) |
| [On Linux, the program is one file that installs and removes itself](install-from-one-file.md) | [On Linux, the program is one file that installs and removes itself, and films and settings stay unless everything has to go](uninstall-keeps-films-and-settings.md) |
| [Short codes, GIF search and the invite page are off, and no server is built in](short-codes-and-gifs-off.md) | [A room has a short code and a link, and iroh's public lookup keeps what they lead to](short-codes-in-irohs-lookup.md) |
| [The repository is private, the code is MIT, and GPL code stays apart](private-and-mit.md) | [The repository is public, the code is MIT, and GPL code stays apart](public-repository.md) |
| [The Linux download has voice but no cameras, and a build from source has both](linux-download-without-pictures.md) | [On Linux, cameras use Cisco's ready-made codec, which each person downloads by pressing a button](linux-cameras-with-ciscos-codec.md) |
| [Voice and camera run in a browser page, directly between people, or through the host's computer](voice-and-camera.md) | [Voice and camera run in our own program, without a browser](voice-without-a-browser.md) |
| [GitHub runs the checks for each pull request and each push to main](check-on-github.md) | [The checks for a pull request run side by side on several of GitHub's computers, and end in about four minutes](checks-side-by-side.md) |
| [The checks for a pull request run side by side on several of GitHub's computers, and end in about four minutes](checks-side-by-side.md) | [Start the longest checks first and share the builds they use](start-the-longest-checks-first.md) |
| [Speed and memory are measured first, and improved against numbers](performance.md) | [Measure typical messages in seconds instead of timing a whole film](message-costs.md) |

## Adding or changing a decision

1. Before you build a feature, copy [template.md](template.md) on the feature's branch. The file name says the decision, without a number: `no-window.md`.
2. Write "user" only if you can quote the user's own message. Issues, briefs and summaries are mostly written by agents, also when GitHub shows them under the user's name. When in doubt, write "agent".
3. Don't invent reasons or alternatives. If nobody wrote down why, say so.
4. Status is **accepted** (what the project does or will do; "Built" says how far it is), **proposed** (waiting for an answer or a test) or **replaced by** another page.
5. To change a decision, write a new page and mark the old one as replaced. In an old page only change its status, "Built", links, typos, and questions that got an answer.
6. A page says what and why, in less than a screen or two. How it works goes in the other documents in `docs/`, and each links to the other.
7. Leave private things out: names, addresses, room codes.
8. Run `cargo test -p wt-protocol --test adr`. It prints the lines this index is missing.
