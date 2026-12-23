# What an issue's own work reads is no friction

Two workers read pstack-cli as their issues asked, and neither ran it. One issue said pstack-cli's tests fail, then, apart from that name, "Both are in `cmd/main/coverage_wbtest.mbt`". The other asked to measure each tool made alike: a call read `core/json.mbt`, which the session read in another tool too, and `core/core.mbt` beside it. No help could spare either, and both were counted. So, with ADR 0005's rules and ADR 0006's, these are no frictions:

- **A path the issue writes alone**: whole and below a directory, where the issue holds the tool's name and, of the checkouts whose name it holds and the worker's own, only the tool's tracks the file. A directory of a path is a name held (`…/worktrees/moontractor/…`): a friction report's evidence names a tool in no other way, and its worker reads the files it lists. In a person's words a path still names no tool (ADR 0010).
- **The directory of a file the issue names**, read by the call that reads the file, or a later one: its look around it.
- **A file beside a surveyed one**: read by the same call, in the directory of a file the session read in several checkouts, not the root; or alone by a later call, two other checkouts surveyed.
- **A directory only listed** (`ls`), below the root, by a call whose other reads of the tool are each spared, its configuration or a named file among them.
- **A file named beside a thing of the tool's**: one sentence holds `<tool>'s <thing>` and the end of the file's path, and a directory above that end holds the thing between its hyphens. A worker sent to do "as agent-cli's skeleton does it" in factorium.toml read its crates/agent-cli-skeleton/templates/factorium.toml, and the root to find it: the root, read by a session whose other reads of the tool are each so named or spared, is none either.
- **Another tool's skill, read by a worker of a missed-tool report**: its when-to-use sentence is data for the one the worker rewrites, as a survey reads.
- **A name the issue writes alone beside the tool's**: one sentence, or list item, holds the tool's name and the file's name with no directory ("tide-xcode: … claimed through `Claims.swift`"), where of the checkouts whose name the issue holds and the worker's own only the tool's tracks a file of that name.

Each is decided as the frictions are counted, from what the store keeps.

## Considered Options

- **A path alone, whichever checkouts track it**: `packaging/release.sh` is in most of them, and an issue means its own.
- **Every read of a call that holds a surveyed file**: of 2657 reads left by the other rules of the store on one host, it spared 180, a tool's source read in a call that also listed `docs/adr` among them. The surveyed file's directory spared the one measured.
- **A later file beside one surveyed with one other checkout**: it may be the worker's own, sparing all it then read there to learn the tool.
- **The directory above a directory the issue names**: sent to one crate, a worker searched every crate for a rule.
