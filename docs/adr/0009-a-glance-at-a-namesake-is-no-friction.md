# A glance at a namesake is no friction

A session asked how to embed `rex`, a program with no checkout here. One call ran `rex --help`, listed factorium-rex and read its README, to see whether that was rex's source. It was not, and the session never ran factorium-rex, whose help could not have answered one with no reason to run it.

So, as with ADR 0005's rules, such a read is no friction. It is a glance when the session never runs the tool, before or after, reads only its root and README, and the call that reads asks the help of a program, no tool here, whose name is a part of the tool's between its hyphens.

The store keeps, in `used`, the tools each session ran, so a session that runs the tool later makes its earlier reads count. Records read before that table was are read again, once.

## Considered Options

- **Any root or README read by a session that never runs the tool**: a README read in place of the help, the tool then left alone, is a friction.
- **The other program run in the calls beside the read**: an agent that runs `rex` and later opens factorium-rex may be after factorium-rex; one call for both shows one question.
- **The other program only run, not asked for its help**: `git status` beside a look at a tool named git-something studies nothing.
- **Another tool here as the program (`factorium --help`)**: that session works with the host's tools, and factorium-rex's help may be what it lacked.
