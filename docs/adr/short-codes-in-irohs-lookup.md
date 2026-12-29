# A room has a short code and a link, and iroh's public lookup keeps what they lead to

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** user and agent
- **Built:** yes, on Windows tried only under Wine

The long invite (`WT-…`) has some 250 letters: fine to paste, impossible to read out or type. The original's short codes work through its author's server, which we don't use.

## What the user asked

Asked to choose between iroh's public servers and "a small server that you keep running":

> wdym be "a small server that you keep running"? Idk man, i want an easy way to connect users. Maybe we can use stremiowt-rs:// urls to share rooms, but having a small database somewhere could solve that? or using the iroh public server maybe, idk

So the wish is the user's: an easy way to connect people. They named links, a small database and iroh's public server, and ended with "idk". The way is the agent's.

## What the agent chose

- **iroh's address lookup (`dns.iroh.link`) keeps the invite, encrypted, under a key made from the short code.** It is free, needs no account, and answered fast and every time when it was measured. Nobody has to run a server. The user was told that this is tried first, and has not answered.
- **[Direct connections](direct-connections.md) left this server out on purpose**, so that one server less learns about a room. It comes in now because a short code has to lead somewhere. It learns the IP addresses of the host and of whoever types the code, when, and that they belong together. It does not learn the code, the room, the tunnel's address or the film. It belongs to the company whose meeting servers we already use, but a room that only used the tunnel had no contact with it before.
- **Ten characters, new and random for every room**, from digits and capital letters without I, L, O and U. Capitals, spaces and hyphens don't matter, and O, I and L count as 0 and 1. The code is all the protection the record has, so it can't be shorter: with the slow function that makes the key (Argon2id, 64 MiB, 3 rounds), a stranger who tries 1,000 codes a second needs some 36,000 years for all of them, and one fast graphics card some 21,000. With eight characters it would be 35 and 20.
- **The room never waits for it.** The long code is there at once and stays, also for friends with the original. If the lookup doesn't answer, the panel says so in one sentence and the program goes on trying.
- **What is found is a stranger's text until it has passed every check of a pasted invite**, its size included.
- **The same code follows the room.** If the invite changes, the record changes. It is written again every half hour, and emptied when the room closes.
- **Links are `stremiowt-rs://join/CODE`**, with a short or a long code. Never `stremiowt://`, which is the original's.
- **A click on a link asks first.** Any web page can open such a link, and joining shows a stranger the person's name and IP address. So the panel asks "Join this room?" with the code from the link, and nothing is contacted before the answer. Until then another link changes nothing.
- **A setting turns it off** (`shortCodes`), and then nothing contacts `dns.iroh.link`. It is on by default, because it is the easy way that was asked for. A room only for the home network never uses it. "Always use the tunnel" does not turn it off: that hides the host from the guests, not from this server.
- **Whoever runs a server like the original's keeps `shortCodeServer`**, with its codes of eight characters.

## What can go wrong

- iroh's terms neither forbid this nor allow it clearly. Its public servers are "suitable for development and hobby use only", without a promise that they stay up, and iroh may block who uses them too much. Then the long code is what is left.
- Whoever has the code can also overwrite the record, so a guest could send the next guests to another room. The checks look at the kind of address, not at whose it is.
- If the program dies, the record stays up to seven days and leads nowhere. Our program follows none that is older than a day. A shorter time would shut out people whose computer's clock is wrong by hours.
- Someone who watches the network sees that this computer talks to `dns.iroh.link`, and when.

## Set aside

- A small database of our own: somebody has to run it and pay for it. It comes back if this fails.
- Eight characters, like the original's: see above.
- A record with only the host's address in iroh's network: friends without a direct connection could not get in.
- Joining at once on a click: see above.

## Not built or not tested

- Nothing changes the invite of an open room yet, so no code has had to follow one.
- Between two networks it was tried with one pair of home connections: six joins with a code, and all of them got in. See [DIRECT.md](../DIRECT.md#between-two-home-connections).
- How long a record really stays. Seven days is what the published code says.
- A click on a link on a real Windows PC. Under Wine only the registration was looked at.
- Some chat programs may not make these links clickable. The link can then be pasted where the code goes.

## See also

- [Issue 35](https://github.com/jaimeferj/stremiowt-rs/issues/35), with the measurements
- [GIF search and the invite page stay off](gif-search-and-invite-page-off.md), [no telemetry](no-telemetry.md), [the program's settings](../APP.md)
