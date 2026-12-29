# On Windows, our script gets into Stremio's page through a debugging port with a random number

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, tried under Wine only

The user asked for Windows, with Stremio 5 ([quotes](windows.md)). How our script gets into its page is the agent's choice. The way used [on Linux](script-in-stremio-page.md) needs a local server between the app and its page, and on Windows there is none.

## What the agent chose

- **Our program starts the normal Stremio and asks its browser for a debugging port.** The original does the same. Nothing is installed in Stremio or written to its profile, and the login and settings are the usual ones.
- **Windows picks a free port each time**, and the browser writes its number in Stremio's own folder, where we read it. The original always uses 9333, so the two never meet there.
- **The page script is the same one as on Linux.** Only how it talks to our program differs.
- **An open Stremio is never closed.** Windows allows one Stremio for each person, and one that is already open has no port. The person is told to close it and try again. If it has one, we use it as it is: an earlier run of our program has left it open, or the person has asked for a port that is free. One that the original has opened is not used: its browser does not write the number down.
- **When our program leaves**, the page loads again without our script, and Stremio stays open. If our program dies, [the film goes on](film-goes-on-if-we-die.md), as on Linux.
- **As administrator, a setting for the whole computer is needed**, because the browser ignores the usual one then. It is there only while Stremio starts, and never replaces one that somebody else has put there. If another person on that computer opens Stremio in those seconds, theirs gets a port too, until they close it. If our program is killed in those seconds, the setting stays until it starts Stremio again.

## What others can do with the port

It is open until Stremio is closed, also after our program has ended. Whoever finds it can do in Stremio's page all that the person can, and read their login.

- **Programs of the same person** can find it. They could already read Stremio's files, where the login is.
- **Programs of another person on the same computer** could find it by trying every port. This is new, and the price of this way. The original has it too, always with the same number.
- **Websites cannot use it**: a page cannot read what the port answers, and the browser refuses a debugger's connection that comes from a page. Both are the browser's defaults, and we don't loosen them.
- **Other computers cannot**: it only listens to this one.

## Set aside

- **A local server in between, as on Linux**, with the app's option for another address: another address means a second login and separate settings.
- **Pretending to be `web.stremio.com`** on this computer: it needs a certificate that the whole computer trusts.
- **A pipe instead of a port**, which nobody else could find: the app starts the browser itself and cannot hand it one.
- **Our page script calling us** at an address on this computer: the browser asks the person for permission first, and the script would still need a way in.
- **Closing the open Stremio for the person**, after asking: it can only be done by force, and a sentence that says what to do is enough for now.

## Not built or not tested

- **On a real Windows PC.** It works [with the real Stremio 5 under Wine](windows-real-stremio.md), and there only as an administrator: for Wine every program is one. For everybody else, which is the usual case, it was only tried with a stand-in for Stremio. The original does it in the same way.
- **Two people logged in to the same Windows at once**, both with Stremio open: the second one's streaming server gets another port than the one we ask.

## See also

- [Building and testing for Windows](../WINDOWS.md), [how the link works](../STREMIO.md), [issue 2](https://github.com/jaimeferj/stremiowt-rs/issues/2)
