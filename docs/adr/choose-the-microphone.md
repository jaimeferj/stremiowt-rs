# You can choose the microphone for the call

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, on PipeWire and Windows; tried with made-up microphones on Linux

## What the user asked

> Btw, i wanna be able to select wich mic i wanna use in the call. Create a new issue for that and work on it

## What the agent chose

- In the call, choose by name in the panel, the icon's menu or the terminal. The system default comes first. Keep the choice on this computer, not in the room.
- Choosing while off never turns it on. While on, change the input of the same call, still with echo cancellation. If a chosen microphone goes away, turn it off and say so. Never ask for another in its place.
- On Windows use the names and identifiers from the call library (WASAPI). On Linux do as OBS does: ask the PulseAudio service for descriptions, keep the source names and leave out monitors. PipeWire answers that too.
- Leave out PipeWire sources with several ports. Pinning the source cannot stop it switching from a headset jack to a built-in microphone before we hear of the unplug. For a source with one port, remember that port with its name.
- Open that PipeWire source through ALSA, with a configuration just for the call. The library then gets small blocks of sound and still does the echo cancellation. No change to the computer's sound settings or to the library.

## Set aside

- Opening the source directly through the library's PulseAudio driver: it gives us two seconds of sound at once. Opening it ourselves would lose the library's echo cancellation.
- Choosing on plain PulseAudio: in a test its ALSA plugin switched to another microphone when the chosen one went away. There and on plain ALSA keep the system default only.
- Choosing the camera or the loudspeaker is separate work.

## Not built or not tested

- No real microphones tested. Linux selection needs PipeWire's PulseAudio and ALSA parts.

## See also

- [Issue 44](https://github.com/jaimeferj/stremiowt-rs/issues/44), [Calls](../CALLS.md), [Voice and camera](voice-without-a-browser.md)
