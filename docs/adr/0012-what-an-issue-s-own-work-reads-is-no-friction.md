# What an issue's own work reads is no friction

Two workers read pstack-cli as their issues asked, and neither ran it. One issue said pstack-cli's tests fail, then, apart from that name, "Both are in `cmd/main/coverage_wbtest.mbt`". The other asked to measure each tool made alike: a call read `core/json.mbt`, which the session read in another tool too, and `core/core.mbt` beside it. No help could spare either, and both were counted. So, with ADR 0005's rules and ADR 0006's, these are no frictions:

- **A path the issue writes alone**: whole and below a directory, where the issue mentions the tool and, of the checkouts it mentions and the worker's own, only the tool's tracks the file.
- **The directory of a file the issue names**, read by the call that reads the file: its look around it.
- **A file beside a surveyed one**: read by the same call, in the directory of a file the session read in several checkouts, not the root.

Each is decided as the frictions are counted, from what the store keeps.

## Considered Options

- **A path alone, whichever checkouts track it**: `packaging/release.sh` is in most of them, and an issue means its own.
- **Every read of a call that holds a surveyed file**: of 2657 reads left by the other rules of the store on one host, it spared 180, a tool's source read in a call that also listed `docs/adr` among them. The surveyed file's directory spared the one measured.
