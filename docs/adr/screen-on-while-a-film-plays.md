# The screen stays on while a film plays, and for one minute after it stops

- **Status:** accepted
- **Date:** 2026-12-29
- **Decided by:** agent
- **Built:** yes, on Linux; tried in a sandbox with GNOME's own service, not on a real desktop

Our Stremio runs [without the desktop's message bus](own-stremio-next-to-others.md), so it cannot keep the screen on by itself. Our program does it.

## What the agent chose

- **Our program asks the desktop to keep the screen on when a film starts to play**, in the way that GNOME and KDE both have.
- **It lets go one minute after the film stops**, not at once. On a computer that nobody has touched for a while, GNOME turns the screen dark the moment it is let go. In a room that would happen each time somebody else pauses, or everybody waits for one person.
- **It lets go at once when Stremio closes or our program ends.** If our program dies, the desktop forgets the wish by itself, and the screen may go dark although [the film goes on](film-goes-on-if-we-die.md).

## Set aside

- **Let go at once on pause.** That was the first plan, and what a player for one person does.

## Not built or not tested

- The screen of a real desktop, and any desktop other than GNOME.

## See also

- [What our Stremio cannot do without the bus](../STREMIO.md#what-the-app-cannot-do-without-the-bus)
