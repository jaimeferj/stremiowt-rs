# One person's subtitle can be used for everyone, from each one's own list if it is there

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, on Linux; seen between two real Stremio apps in a sandbox, and in rooms with the original

This is about which subtitle is used. Its timing is another matter.

## What the user asked

> Another issue we could open is subtitle selection sync, not sub sync. Sometimes films dont have subs in them and someone has to find the correct substitle, then when one good is found we should be able to tell the others in the group to sync theirs so they also use th correct one.

Asked whether it should apply at once or be accepted first, and how it should reach the others:

> right away is fine, with the notice and way back. i would prefer native support for both having the same addon, so we dont have to share the subs per se. If they have them, check that they have the same subs listed (hashing them using url? idk). If one of them dont have the sub bc no addon or because not in their list, then fallback to sending the sub file

## What the agent chose

- **Anyone in the room can share, also when only the host controls playback.** It does not touch the playback of others.
- **A short hash finds the subtitle in the other's list**: of the add-on's name, the subtitle's id in it and its language. These are the same for everyone, also when the add-on gives each person a different address.
- **The contents confirm it before it is shown.** If the text is not the same, or cannot be loaded, the file is asked for.
- **No address leaves the computer**, not even as a hash, because it may hold the key of somebody's account.
- **The file is sent only when somebody asks for it**, as text, compressed and in small pieces, sixteen for each time the receiver asks. They travel beside the other messages, so that a pause never waits behind them.
- **What arrives is not trusted.** Only SRT, VTT and ASS, up to 1 MiB, and never an address to open. Stremio's own functions load it, as if the user had picked a file.
- **A subtitle inside the video is chosen by its place, language and name.** Its text cannot be read, so there is no file to fall back to: both sides are told when it does not work.
- **It belongs to one film or episode.** Whoever joins later or reloads the page gets it from the person who shared it, or from someone else who has it if that person left.
- **Going back lasts.** Whoever returns to their own subtitle, or picks another in Stremio's menu, does not get the shared one again by itself until somebody shares anew. A button in the panel brings it back.
- **Four new messages of our own, none of the original's changed.** Their names start with `rs-`, so a later version of the original cannot mean something else by them. The original drops messages it does not know; whoever shares is told that this person's program did not answer.

## Set aside

- Always sending the file: the agent's first idea. The user prefers the subtitle of each one's own add-on.
- Sending the address: it may hold an account key, and a message would make another computer open an address.
- A hash of the address, which the user suggested as one way. The agent built it and took it out after a review: with the hash, others in the room could try keys or passwords until one gives the same. Nothing is lost, because the text is compared anyway.
- Keeping the subtitle in the relay for those who join later: the relay would no longer behave as the original's.

## Not built or not tested

- Real subtitle services and real accounts: the tests use small add-ons of their own.
- A long text through a real tunnel, and Windows.
- A shared subtitle may not fit another copy of the film. We only warn when the lengths differ.

## See also

- [How it works](../SUBTITLES.md)
- [Issue 12](https://github.com/jaimeferj/stremiowt-rs/issues/12)
- [The original's protocol](same-protocol.md), [our script in Stremio's page](script-in-stremio-page.md)
