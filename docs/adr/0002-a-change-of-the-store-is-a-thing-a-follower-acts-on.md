# A change of the store is a thing a follower acts on: not how far a scan read

agent-cli's rule (`agent-cli help database`, "Changes"; the owner's decision of 2026-12-06): every write that changed something appends one change per thing it changed, and every read answers the store's cursor. frictionfit applies it to five of its six tables, each a kind of `frictionfit changes`, typed in `frictionfit_core::kept`:

- **`started`** (`Began`): `init` began frictionfit; from then on scans start.
- **`friction`** (`Found`): a scan kept a friction. Its evidence's `text`, an excerpt of what the agent wrote in its session, is free text that may name anyone: `AgentText`, marked personal (`x-personal: text`), so the change holds it `[redacted]` while the table keeps it whole for the report. The tool calls are kept as they are: their secrets are already masked, and they are what a follower needs to see what was read.
- **`working`**: a scan found a session in a tool's own repository, so its reads of that tool stop counting in `doctor`.
- **`ran`**: a scan found a directory a session ran in, so its reads stop counting while factorium says the control center is there. Every session's is kept, not only the control center's: which directory that is may change.
- **`reported`**: `next --all` filed or commented a friction, and in which issue.

**`scanned` is no kind.** It is the scan's own place in each session record (lines and bytes read), upserted on every scan of a grown record: nothing a follower acts on, and a change of it on every scan would bury the frictions. A follower that needs it reads `db export`.

`doctor` answers the cursor beside its counts, read in their transaction, as `db export` does: both answer the store's state.

`AgentText`'s schema is written by hand: a derive's mark on a field would be an attribute only outside Flux, which `verify.sh --gate` refuses for every attribute but the derive itself.

## Considered Options

- **Every table a kind, `scanned` too**: the rule read to the letter; rejected for the noise above.
- **`working` left out as bookkeeping**: it changes what `doctor` counts, so a follower of frictions needs it.
