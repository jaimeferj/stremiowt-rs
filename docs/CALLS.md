# Calls

The people in a room can talk to each other, and see each other. Why it is made like this is in
[Voice and camera run in our own program, without a browser](adr/voice-without-a-browser.md).

**Built:** voice and cameras on Linux and Windows. **Not tested yet:** pictures on a real Windows computer, and a real camera with
the downloaded Linux program. Both [downloads](https://github.com/jaimeferj/stremiowt-rs/releases) include the call program.
Everybody who wants to join a call needs that program, and so does whoever opens the room. Use the same version.

## For the people in the room

- The panel inside Stremio has a part "Voice call", with a button to join and switches for the microphone and the camera. The icon's
  menu has the same, and so has a terminal: `stremiowt-rs call on|off`, `mic on|off` and `camera on|off|show`.
- **The microphone and the camera are off** when you join, each time, until you turn them on. Off means closed: your system's own sign for them goes
  out too.
- **Choose a microphone** below the microphone switch or in the icon's menu. In a terminal, `stremiowt-rs mic list` marks your choice with `*`.
  Use the full name, for example `stremiowt-rs mic use Desk Mic`. Use `stremiowt-rs mic use` without a name to go back to the system default.
  The choice stays on this computer for future calls. Change it while talking or while muted. If a chosen microphone goes away, you stay in the
  call with the microphone off. Plug it back in or choose another, then turn the microphone on yourself.
- **To hear somebody less, move the slider next to their name**, from 0 to 100 %. In a terminal, `stremiowt-rs volume 40 Ana`. Only you hear the difference,
  and nobody is told. The others, the film and your microphone stay as they are. It lasts until you leave the room or they join the call again.
  [It doesn't go above 100 %](adr/turn-each-person-down.md): to hear somebody quiet, turn the others and the film down.
- **Only people who can be seen in the room** and who joined the call can hear and see you.
- The cameras are [inside Stremio's window](adr/cameras-in-stremio.md), above the film, also in full screen. Turn your camera on or choose **Show the cameras** to see them.
  Drag a picture to move it. Pull a corner to resize it. Close someone else's picture to stop receiving it. **Show the cameras** brings it back.
  While you look at pictures, somebody else's new camera shows up too. Otherwise nothing shows up on its own.
- **The crossed-out eye hides your picture only for you.** Use **Show my own picture** or `stremiowt-rs camera preview on|off` to change that.
  Stremio's page remembers the positions and sizes, and the settings whether to show your own picture. Neither keeps the names or identifiers of the people in the call.
- **To stop sending, turn Camera off.** While it is on, a red dot stays on your picture. If you hide that, the sign stays on its own.
  Closing that sign turns your camera off. Nothing is sent until Stremio has drawn your picture or, if you hid it, the sign.
- **Your camera is shown in Stremio, so Stremio has to be open.** While it cannot show it, for example when you minimize it, your camera is paused and
  the panel says so. It opens again by itself when Stremio is back within a minute, unless you turned it off meanwhile.
  After that it stays off until you turn it on. The others' pictures are not received meanwhile. The voices go on.
- **For a slow connection**, start with the call panel's targets of 256 kbit/s up and 256 kbit/s down, and at most 240p for your camera.
  Lower the upload if your picture interferes with speech. If the film stalls when you watch others, lower the download or untick **Receive cameras**.
  Choose **Off** for the resolution to disable your own camera. The choices are saved on this computer. They never turn on your microphone or camera.
- **Under "Camera settings" you can tune the rest yourself**: 10, 15 or 30 frames per second, the bitrate of the largest picture you send (or "By resolution"),
  "Prefer H.265 for my camera", and "Reduce video when upload is congested". Everything takes effect during the call, without turning the camera off.
  For another frame rate or 480p your camera [opens again by itself](adr/camera-opens-again.md). Until then your last picture stays.
  "Active video targets" shows what is being sent while somebody watches. "Restore call defaults" brings everything back.
- **Under "Advanced" you see what the call really sends and receives**, in kbit/s, about once a second: all of it, the size your camera sends, and for each other
  person the size that arrives and how much. A dash is something nobody has measured, for example while nobody watches you. The film, the room's messages, and what the host passes on
  for others are [not in it](adr/live-numbers.md).
- **H.265** gives a better face at the same bitrate, but it needs a graphics card that can encode it, and everybody else in the call must be able to show it.
  If not, your camera sends H.264, and nobody has to do anything. It is off until you turn it on.
- With "Reduce video when upload is congested" (on by default) your picture gets smaller while your connection is full, and slowly better again. If even the
  smallest one is too much for 6 seconds, your camera waits and the voice goes on. The panel says so, and the camera comes back by itself when the
  connection is less busy. Until then the others see its last picture. For now this works only in a call of two.
- If your upload target cannot fit a picture for everyone, your camera turns off. Raise the target or wait for fewer people, then turn it on again.
  **Show the cameras** retries incoming video after a sustained slowdown. If even voice may exceed your target, the panel warns you rather than cutting people off.
- **The people in the call can see each other's IP address**, except with "Always use the tunnel" in the icon's menu. The panel says so before you
  join. The computer that opened the room sees every address either way: see [direct connections](DIRECT.md#with-real-servers).
- **Use headphones.** Without them your microphone also hears the film. The echo filter knows the voices, but not the film, which comes from another
  program: some of it stays audible to the others.
- Friends with the original StremioWT stay in the room, and notice nothing. A room that one of them opened has no calls, because their computer has no relay
  for them.
- **Without a video codec you can still talk.** The panel says so when you turn your camera on or ask to see the others. The others
  hear you as always.
- **On Linux the panel then offers one**: [Cisco's](adr/linux-cameras-with-ciscos-codec.md), 630 KB, under "Voice call". Press **Download**, and when it is there turn
  your camera on, or choose **Show the cameras**. Nothing is downloaded before you press. **Remove the video codec**, in the same place, deletes it:
  a camera that is on stays on until you turn it off, and the next time you are asked again. Only for 64-bit Intel and AMD processors.
- If the call fails, the film goes on.
- `stremiowt-rs-call` has to be in the same folder as `stremiowt-rs` when that starts. Without it the panel, the icon's menu and `--help` say nothing of calls, and the rest works.

## How it works

`stremiowt-rs` starts `stremiowt-rs-call` when its person joins, and ends it when they leave the call or the room. Nothing of it runs while nobody
calls. On the computer that opened the room a second one runs as soon as anybody is in the call: the relay. It stays there when
[somebody else becomes the host](FAST.md#8-passing-the-host), and the call goes on.

### Who is in it

The room says who is in the call, with messages that only our own programs know. The original's programs ignore them.

| Type | From | Fields | |
|---|---|---|---|
| `rs-call-here` | anyone in the call | `id`, `asks` | when they join, every 20 s, and after somebody new was heard. With `asks`, every 5 s, until they have heard of the relay |
| `rs-call-gone` | the same | `id` | when they leave |
| `rs-call-relay` | whoever opened the room | | the relay for calls is there: when it starts, and when somebody new comes or asks |

`id` is a public key in 64 hexadecimal digits, made for that one call. An `id` counts only if whoever sent it is in the room, and nobody else there has it.
Two people in a room may have the same name, so people in the call are told apart by their `id`. The room's server, which knows who sent what, watches
over it: each person has one `id`, and as long as it is theirs nobody else can say `rs-call-here` or `rs-call-gone` for it. When they take another
one or leave the room without a word, the server says `rs-call-gone` for them. It passes on `rs-call-relay` only from whoever opened the room. Somebody who has not said
`rs-call-here` for 70 s is not in the call any more.

Whoever leaves the room hangs up first, so the call shows it at once. But their program waits only a second for that to get through. If it does not, as
when a computer is switched off, the others still see them in the call until the server notices that they are gone, after 45 to 75 s. They are not heard
any more from the start. In the list of people in the room they stay that long either way, as with the original.

Once somebody has left the call or the room, the server forgets their `id`, and anybody in the room may say it as their own. So a person in the room can
let somebody back in who left, under their own name. That takes both of them, because only the one who left has the key. It helps nobody: a person in
the room can just as well pass on what they hear.

What is said is encrypted between those keys, so neither the tunnel nor the relay can listen. But the keys come through the room, so **whoever opened the
room could hand out keys of their own and listen in**. You trust them with that, as with the rest of the room.

### How the sound travels

Everybody sends their voice to everybody else, over [iroh](https://github.com/n0-computer/iroh).

1. **Directly**, if "Always use the tunnel" is off and both networks allow it. For that, a computer needs to know its own public address. It asks one of
   iroh's free servers, once, before it calls anybody, and then forgets that server. So no call goes through them.
2. **Through the relay of whoever opened the room** otherwise. That is iroh's own relay, in `stremiowt-rs-call`. It listens only on their computer;
   the room's server passes on to it whatever comes for `/call/`, so it goes the same way as the room: through the tunnel, or over the local network.
   It lets in only who knows the room's code and is in the call: `stremiowt-rs` tells it their `id`s, and it cuts off whoever is not there any more.
   It stops when the call is over, and starts again after 5 s at the earliest.

A direct connection that gives no answer for 1.5 s is given up, and the call goes on through the relay. If the direct one works again, the call
goes back to it. But the public address is asked for only once: if yours changes during a call, because you go from Wi-Fi to the phone's network,
the call stays on the relay until you leave it and join again.

In a room with friends only on direct connections, because its tunnel failed, there is no call: there is nothing to fall back to.

### The two programs

They tell each other everything in lines of JSON, on the input and output of `stremiowt-rs-call`. The words are in `crates/wt-call/src/wire.rs`. Closing its
input ends it. The pictures go the same way: `stremiowt-rs-call` says `picture` with a JPEG. `stremiowt-rs` hands it to Stremio's page
(`cameras.js`) and answers `drawn` with the width it has there, or 0 if nobody can see it. Only then comes the next, sized to that width rounded up to
16 pixels at a time, never wider than the original. `STREMIOWT_CALL_LOG=debug` makes it write what it does to the terminal of `stremiowt-rs`; that includes people's addresses.

How loud each person is goes along with the list of people, in `volumes`. `stremiowt-rs-call` says in `ready` whether it knows them. Next to one that doesn't,
the panel shows no sliders.

While "Advanced" is open, the page asks once a second (`stats.js`), `stremiowt-rs` asks `numbers`, and `stremiowt-rs-call` answers once with what the libraries have measured.
`stremiowt-rs` puts the names in the place of the `id`s and hands it to the page. `ready` says whether `stremiowt-rs-call` knows it; without it there is no "Advanced".

It has to be in the same folder as `stremiowt-rs`.

### On Windows

Keep `stremiowt-rs-call.exe` next to `stremiowt-rs.exe`. Start only `stremiowt-rs.exe`. If you install it, it takes both files along.

- SmartScreen may warn that it does not recognise the program. Check that you got it from the project's releases and verify the checksum before running it.
- Windows may ask whether to let the program through the firewall. Allow it on your private network if you trust that network. You do not need to
  open a port on your router.
- If Windows denies access, check **Settings → Privacy & security → Microphone** and **Camera**. Allow access for desktop apps. Windows may not ask
  the first time, and this setting applies to other desktop apps too.
- On Windows N, install the **Media Feature Pack** under Optional features. The [Windows video library](adr/windows-calls.md) needs hardware H.264
  encoding to send a picture and a suitable graphics driver to receive one. Without an encoder you can still talk.

### The microphone on Linux

[Choosing by name](adr/choose-the-microphone.md) needs PipeWire with `pipewire-pulse` for names and `pipewire-alsa` for recording. No `pactl` is needed.
If PipeWire groups several inputs under one source, such as a headset jack and a built-in microphone, they are not listed separately or as a group:
unplugging the headset could otherwise turn on the built-in microphone. The system default still follows your computer's choice.
The call uses a private ALSA configuration, not the computer's settings. Plain PulseAudio can move a stream to another microphone on unplug, so on
plain PulseAudio and plain ALSA there is only the system default.

The system default opens through ALSA's `default`, which PipeWire and PulseAudio answer on every usual desktop. Asked directly, both hand over the sound in blocks of
two seconds unless told otherwise, and the library does not tell them. On a system with PipeWire but without its ALSA part (`pipewire-alsa`, which Arch
leaves to you), `default` is the bare hardware: install it if the microphone does not open.

### The camera

With more than one camera, it takes the one with the largest picture: many laptops have a second one that only sees infrared, to recognise a face. Only one
program at a time can use a camera. If another one has it, the panel says so, and the voice goes on.

### How much the call sends

The [slow connection settings](adr/call-quality.md) are targets, **not limits on the network traffic**. Each direction has its own total, in kbit/s.
Allow 64 per other person for voice and its overhead, plus a quarter extra on top of each video rate. Microphones send mono Opus at a target of
20 kbit/s in 40 ms frames, with silence suppression. Camera decisions assume everyone is talking, even when they are not.

| Picture | Video target "By resolution", kbit/s | Planned with voice and overhead, kbit/s per other person |
|---|---:|---:|
| 256 × 144 | 48 | 124 |
| 320 × 180 | 60 | 139 |
| 426 × 240 (default) | 75 | 158 |
| 640 × 360 | 225 | 346 |
| 854 × 480 | 300 | 439 |

Linux sends 260 × 146, 430 × 242 and 626 × 352 instead of the first, third and fourth, [because of Intel's driver](adr/linux-cameras-in-the-graphics-card.md).

These are for 15 frames/s, the default. With 30 frames/s the bitrate stays the same, so each frame gets less of it. A bitrate you choose yourself replaces
the target of the largest picture only, and never goes over what the upload target leaves. The smallest one in the table is always on offer too. H.265 uses the same targets.

The sender counts distinct other people admitted to the call, even if they have hidden the pictures. Nobody watching means no frames sent.
The camera opens with 360p or, if selected, 480p, and with the selected frame rate. If one of these changes, [it opens again](adr/camera-opens-again.md).
Apart from the smallest, no size with more lines than the camera gives is offered.
Only requested sizes are encoded and the ceiling applies to what goes out.
At the defaults, two people can send 240p, three can send 144p (two copies at 124 each), and four or more keep voice only for outgoing media.
The receiver splits what is left after voice among the cameras you want to see. It starts small without a capacity estimate. A camera with no affordable
size is skipped. Two seconds with more incoming traffic than the download target, or on a line that could not even carry the smallest picture, stop
the camera too, until **Show the cameras**.

Programs from before these settings send one picture only, 640 × 360 at 500 kbit/s. That is shown as before, over the download target, because the
receiver has nothing smaller to choose. **Receive cameras** turns it off. They see our picture as any other.

The targets do not limit retries, bursts, the film, or forwarding other people's calls through the room relay. Measure those separately.

In a call of two, the sender looks at its connection five times a second. It takes the bitrate down when 5% of the packets get lost, when they queue for
100 ms more than usual, or when it sends more than the upload target or the connection's estimated capacity, for a second (half a second if it is
much worse). It goes up again by a third after 8 calm seconds. A bitrate that failed within 30 seconds of really sending it is tried again after 16, then
32, and at most 128 calm seconds, until it holds. [Tried](adr/call-quality.md#what-we-measured) between two containers on one computer, not on a real slow connection.

Whether a program can show H.265 is said on a track of its own in the call, `wt-hevc-v1`. Programs that do not say it get H.264.
H.265 only comes from the graphics card or from Windows: VA-API (Intel, AMD) or NVIDIA on Linux, Media Foundation on Windows. There is no software
H.265 in the program. On a computer without it the setting does nothing: it sends H.264, tells the others that it cannot show H.265, and so gets H.264.

On Linux the graphics card also needs its driver for video, which not every system installs: for Intel that is `intel-media-va-driver` on Debian and
Ubuntu. Some systems leave H.264 or H.265 out of their drivers. The program tries the card first, and then
[Cisco's H.264 codec](adr/linux-cameras-with-ciscos-codec.md) if the person has downloaded it.
If nothing can write H.264, the camera does not turn on and the panel says why. The voice goes on either way.

The settings are under `callQuality` in `settings.json`, not in room messages: `upload`, `download`, `height` (0 means off), `fps`, `bitrate` (0 means by
resolution), `hevc`, `adaptive` and `receive`. [Why they are like this](adr/camera-tuning.md).

#### In windows of their own

Until somebody has seen the pictures inside Stremio on a real Windows computer, the older way is still there. Write `"cameraWindows": true` in the
[settings](APP.md#settings), which are `%LOCALAPPDATA%\stremiowt-rs\settings.json` on Windows and usually `~/.local/share/stremiowt-rs/settings.json` on
Linux, and start the program again. If the file is not there, make it, with only `{"cameraWindows": true}` in it. Then each camera has [its own window](adr/camera-pictures.md) that asks to stay above the film.
[Closing your own](adr/hide-or-stop.md) with Alt+F4 turns your camera off. These windows have letters for European languages only, and keep their places in `camera-pictures.json`.

## Building it

`crates/wt-call` is apart from the other crates, with a lock file of its own: it brings about a thousand packages. On Linux it needs a C compiler,
`pkg-config` and ALSA's headers (`libasound2-dev` on Debian and Ubuntu, `alsa-lib-devel` on Fedora). To run, it needs only what every desktop has.

```sh
cargo build --release --manifest-path crates/wt-call/Cargo.toml --target-dir target
```

That puts it next to our other programs, where `stremiowt-rs` looks for it and `install` takes it from. Without `--release` it is too slow for live
sound. Before the slow connection settings, the Linux result was 50 MB. In a sandbox without a graphics card, each person's took 50 to 55 MB of memory and 10% of a processor core with voice only,
and 183 to 206 MB and up to 54% of a core with two cameras on.

The Linux program has no H.264 inside. Without a graphics card that has it, it loads Cisco's file, which `stremiowt-rs` downloads into its data folder when its person says so, and only if the file
has the SHA-256 that we know.

On 64-bit Windows, install Rust for `x86_64-pc-windows-msvc` and Visual Studio Build Tools with **Desktop development with C++**. In PowerShell:

```powershell
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --manifest-path crates/wt-call/Cargo.toml --target-dir target
```

This produces `target\release\stremiowt-rs-call.exe`. The C runtime is included; the video encoder and decoder are not.
