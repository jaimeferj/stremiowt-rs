# Every feature has a decision record, and one index says what holds today

- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user and agent
- **Built:** partly: the earlier decisions are still being written down

## What the user asked

> we should create ADRs for every feature that we are talking as my intention or what the agents have as "intention" if i let the agent decide how to do them. But they remain in a adr folder so we know what is the current ADR for the whole project everytime

> Probably the AGENTS.md in the project should (briefly) state so

## What the agent chose

- **Who decided is a field of its own, and "user" needs a quote.** Most texts in this project are written by agents, also the issues that GitHub shows under the user's name. Without a quote, an agent's choice soon reads as if the user had asked for it.
- **The record comes before the code, on the feature's branch**, written by whoever builds it. That is when the reasons are known.
- **A decision that changes gets a new page.** The old one stays, marked as replaced, so the reasons for the change are not lost.
- **File names without numbers.** Several branches add pages at the same time and would take the same number. Two branches that choose the same name are deciding the same thing, and should find out.
- **Git keeps both sides when two branches add lines to the index** (`merge=union` in `.gitattributes`), so they don't conflict.
- **A test compares the index with the pages.** It runs with the other tests and prints the lines that are missing or left over, also after such a merge.

## Set aside

- Numbered pages, the usual way: see above.
- An index written by a program: one more thing to run and to keep. The test already prints the line to paste.

## See also

- [The index](README.md) says how to add a page.
- [Issue 9](https://github.com/jaimeferj/stremiowt-rs/issues/9)
