# Decisions

What this project has decided, one line each. The page behind a line says what, why and who decided.

- **user**: the user asked for it, and the page quotes them.
- **agent**: an agent chose it and gives its reasons. The user may not have seen it, and can change it.
- **user and agent**: the user asked for it and an agent chose how. The page keeps the two apart.

"Built" is about the branch you are reading. On `main`, "no" can mean that another branch is building it.

## Open for the user

Questions that only the user can answer.

- Which meeting server: iroh's public ones (free, no promises), our own (a small server to look after), iroh's paid ones (from $19 a month) or none (direct only if the host's router opens a port)? The agent would take the public ones, since the tunnel is still there when they fail. ([page](meeting-server.md))
- May the app ask the host's router to open a port? It makes direct connections possible without a meeting server, on routers that allow it. The agent would leave it off. ([page](meeting-server.md))

## What holds today

### How we work

| Decision | Who decided | Built |
| --- | --- | --- |
| [Every feature has a decision record, and one index says what holds today](decision-records.md) | user and agent | partly: the earlier decisions are still being written down |

### Connecting

| Decision | Who decided | Built |
| --- | --- | --- |
| [Our apps connect directly when they can, and through the tunnel when they can't](direct-connections.md) | user and agent | no |

## Proposed

Waiting for an answer or for a test.

| Decision | Who decided | Built |
| --- | --- | --- |
| [No meeting server is on until the user chooses one](meeting-server.md) | agent | no |

## Replaced

No longer true. Kept to know why things changed.

| Decision | Replaced by |
| --- | --- |

## Adding or changing a decision

1. Before you build a feature, copy [template.md](template.md) on the feature's branch. The file name says the decision, without a number: `no-window.md`.
2. Write "user" only if you can quote the user's own message. Issues, briefs and summaries are mostly written by agents, also when GitHub shows them under the user's name. When in doubt, write "agent".
3. Don't invent reasons or alternatives. If nobody wrote down why, say so.
4. Status is **accepted** (what the project does now), **proposed** (waiting for an answer or a test) or **replaced by** another page.
5. To change a decision, write a new page and mark the old one as replaced. In an old page only change its status, "Built", links, typos, and questions that got an answer.
6. A page says what and why, in less than a screen or two. How it works goes in the other documents in `docs/`, and each links to the other.
7. Leave private things out: names, addresses, room codes.
8. Run `cargo test -p wt-protocol --test adr`. It prints the lines this index is missing.
