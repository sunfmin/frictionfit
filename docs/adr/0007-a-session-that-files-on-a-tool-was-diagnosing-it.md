# A session that files on a tool was diagnosing it

An agent that finds a tool doing other than its help says reads the tool's source to find where, then files the defect on the tool's checkout (`factorium worker file <tool> …`, `factorium issue add <tool> …`). Its help described the intended behaviour and the binary did not do it: no help could have spared those reads, yet no rule of ADR 0005 left them out, since the session ran in no worktree of the tool and its issue named none of the tool's files. A report filed from them was closed with no landing.

So, as with ADR 0005's rules, a session that files an issue on a tool's checkout makes no frictions of that tool: the scan keeps it in `working` beside the sessions that ran in the tool's repository, and the counts leave out all of its reads of the tool, those before the filing among them. Asking a filing command's `--help` files nothing. The checkout filed on is the first word of the command, past its options, that names a checkout.

A comment on an issue of the tool's checkout (`factorium issue comment <tool> …`) counts as a filing does: either marks a session working on the tool, and a session that asks for a file of the tool to be changed reads that file first. A filing whose word is the variable of a `for` loop (`for r in a b; do factorium issue add $r …; done`) is one on each of the loop's literal words. A filing made inside a script of another language is not seen: the scan reads the command, not the program it runs.

A session that files nothing on the tool, or files on another checkout only, still makes its frictions.

## Considered Options

- **Only the reads after the filing spared**: the diagnosing reads come before it, and they are the ones to spare.
- **A table of its own for filings**: `working` already means "its reads of this tool are no frictions", and the counts read it; a second table would repeat that rule.
- **Only a filing factorium accepted**: a scan reads no tool output, and a refused filing (the checkout not on this host) diagnosed as much.
