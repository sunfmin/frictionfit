# A read at the pinned reference is no friction

A port pins the tool it rewrites: bizkernel-moonbit holds in `.bizkernel-rev` the commit of bizkernel it checks itself against, layer by layer. Its workers read bizkernel at that commit to port it and compare with it (`git show 05b05fa:cli/crates/server/src/projection.rs`), and no help of bizkernel's could carry its implementation. Two such sessions made three keys of bizkernel's report.

So, as with the bump rule of ADR 0005, a read of a tool is no friction when the worker's checkout pins the tool and the call that read it is about the pin:

- **The pin**: a tracked file at the root of the worker's checkout whose name holds the tool's between its `.`, `-` or `_`, and each whole commit hash it ever held in the checkout's history that git finds in the tool's checkout. A pin since moved still pinned that commit when it was read.
- **About the pin**: the call names such a commit, by seven or more hex digits of it, or reads the pin file. A worker that reads `.bizkernel-rev` and lists bizkernel's `examples` in the same call is matching the reference to it.

A read of the tool at another commit, or of its working tree in a call that names no pin, still counts: that is the tool as it is, which the help speaks of.

## Considered Options

- **Every read by a worker whose checkout pins the tool**: a port's worker also learns how to run the tool, which is the help's to say.
- **Only reads that name the commit**: one of the three keys, `examples`, was read beside `cat .bizkernel-rev` and `git cat-file -t <pin>`, not at the commit; it is the same comparison.
- **A declaration in `factorium.toml`**: no checkout writes one, and the pin file is already the one home of the commit.
