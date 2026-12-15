# A look at unlanded work is no friction

A tool's help speaks of what landed. Other sessions read a worker's unfinished worktree: to review its branch, to see whether a fix they wait for is done, to find what left a directory behind. What they read is the work in progress, and no help could hold it. On this host, 2026-12-05 to 2026-12-15, 16 sessions made 189 such reads that no other rule left out, 169 of them by sessions started to review the branch. Each of the 16 was after the unfinished work; one that wants to learn the tool opens its main clone.

So, as with ADR 0005's rules, a read of a tool is no friction when its path is in the worktree of a worker of the tool, at a time when the worker's work had not landed. `factorium workers --all` says which worktree is whose, after it is removed too, and when each worker's work landed (`why` is `landed`, `since` the time). A worker that stopped otherwise never landed.

The path is the one the evidence shows: written from `/` or the home, or below a directory the call moved to. Another read of the same call, in a clone, counts.

## Considered Options

- **Every read in a worker's worktree**: one read after its work landed is of what the help should say.
- **Dropped by the scan**: the reads kept before this rule would still be filed.
- **The worktree kept beside each friction**: a table and a second reading of every record, for what the evidence already shows.
- **A path written from where the call ran (`../web-7-1/src`)**: the evidence does not say where that was, so it counts.
