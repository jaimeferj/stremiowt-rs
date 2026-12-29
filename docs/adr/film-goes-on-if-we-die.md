# If our program dies, the film goes on without us

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** agent
- **Built:** yes, on Linux

Stremio is a program of its own and stays open when ours ends. Our script is then still in its page.

## What the agent chose

- **When our program does not come back within a few seconds, the script goes quiet.** Our button, the panel and the chat disappear, the controls are free again, and it acts on nothing and sends nothing.
- **The film is not touched.** The page is only loaded again, without our script, once no film is open.
- **When our program ends in the normal way, the page is loaded again at once**, as the original does. A film that is open stops for a moment, and Stremio opens it again.

## Set aside

- **Load the page again as soon as our program is gone.** Simpler, and the first version did it, but a crash of ours would stop somebody's film.

## Not built or not tested

- Our program started again does not take over the Stremio from before. It [waits until that one is closed](own-stremio-next-to-others.md).

## See also

- [How the page works](../STREMIO.md#the-page)
