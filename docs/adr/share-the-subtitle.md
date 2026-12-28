# One person's subtitle can be used for everyone, from each one's own list if it is there

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** no: being built on the branch `subtitles`

This is about which subtitle is used. Its timing is another matter.

## What the user asked

> Another issue we could open is subtitle selection sync, not sub sync. Sometimes films dont have subs in them and someone has to find the correct substitle, then when one good is found we should be able to tell the others in the group to sync theirs so they also use th correct one.

Asked whether it should apply at once or be accepted first, and how it should reach the others:

> right away is fine, with the notice and way back. i would prefer native support for both having the same addon, so we dont have to share the subs per se. If they have them, check that they have the same subs listed (hashing them using url? idk). If one of them dont have the sub bc no addon or because not in their list, then fallback to sending the sub file

## What the agent chose

- **Anyone in the room can share, also when only the host controls playback.** It does not touch the playback of others.
- **Two short hashes find the subtitle in the other's list**: one of its original address, one of the add-on's name and the subtitle's id. The second is for add-ons that give each person a different address.
- **The contents confirm it before it is shown.** If the text is not the same, or cannot be loaded, the file is asked for.
- **No address leaves the computer**, because it may hold the key of somebody's account. The hashes are cut to 16 bits: enough to find one subtitle in a list, too little to check a guess of a key.
- **The file is sent only when somebody asks for it**, as text, compressed and in small pieces one after the other, so that a pause never waits behind it.
- **What arrives is not trusted.** Only SRT, VTT and ASS, up to 1 MiB, and never an address to open. Stremio's own functions load it, as if the user had picked a file.
- **A subtitle inside the video is chosen by its place, language and name.** Its text cannot be read, so there is no file to fall back to: both sides are told when it does not work.
- **It belongs to one film or episode.** Whoever joins later or reloads the page gets it from the person who shared it, or from someone else who has it if that person left.
- **Going back is final.** Whoever returns to their own subtitle, or picks another in Stremio's menu, does not get the shared one again until somebody shares anew.
- **Four new messages of our own, none of the original's changed.** Their names start with `rs-`, so a later version of the original cannot mean something else by them. The original drops messages it does not know; whoever shares is told that this person's program did not answer.

## Set aside

- Always sending the file: the agent's first idea. The user prefers the subtitle of each one's own add-on.
- Sending the address: it may hold an account key, and a message would make another computer open an address.
- Keeping the subtitle in the relay for those who join later: the relay would no longer behave as the original's.

## Not built or not tested

- That Stremio lets our script do this was tried in the real app from Flathub, one app alone: reading the chosen subtitle, choosing one from the list, and loading a text. Not yet between two.
- That the original's programs ignore the new messages is read in their code, not tried.
- A shared subtitle may not fit another copy of the film. We only warn when the lengths differ.

## See also

- [Issue 12](https://github.com/jaimeferj/stremiowt-rs/issues/12)
- [The original's protocol](same-protocol.md), [our script in Stremio's page](script-in-stremio-page.md)
