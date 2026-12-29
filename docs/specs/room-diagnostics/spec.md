# Finding out where a room got stuck

After a failure, a person can restart once and still find the evidence for [#83](https://github.com/jaimeferj/stremiowt-rs/issues/83).
Keep the current and previous logs private, bounded and removable. The room must work without them.

`stremiowt-rs logs` gives paths without starting Stremio or printing the files. A tester should be able to tell
which build ran, whether the page appeared, whether the room connected and admitted friends, how many people
were loading, and whether a call started. Record changes, not periodic snapshots. Distinguish fatal room errors.

New entries must use only fixed labels, build details, flags and counts. No chat, invites, names, media, addresses,
uploads or protocol changes. Existing logs are not anonymous. Explain how to review an excerpt before sharing it.
