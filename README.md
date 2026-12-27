# frictionfit

`frictionfit` finds where AI agents read a tool's source to learn what the tool's help should have said. It reads this host's Claude Code (`~/.claude/projects`) and `agy` (`~/.gemini/antigravity-cli/brain`) session records after the fact, never refuses anything, and answers each tool's frictions by key (`<tool>:<file>`), so the tool's help can grow to hold what was missing.

It also finds missed tools, sessions that should have chosen a tool and did not, so the tool's when-to-use sentence (its skill's `description`) can say what people ask. A tool is a Git checkout with a program. See the [glossary](GLOSSARY.md) and [design history](docs/adr/).

## Install

```sh
brew install sunfmin/tap/frictionfit
frictionfit init
```

Run `init` once per host. It saves the time to start scanning from. By default frictionfit looks for Git checkouts under `~/Developments`. Set `FRICTIONFIT_ROOT` or pass `--root <DIR>` to choose another directory. Git origins identify other clones of the same tools.

## Use

Run `frictionfit --help` for the manual and `frictionfit <command> --help` for the inputs and output of each command.

- `frictionfit doctor` scans new records and counts recent frictions by tool. Use `--since <date>` to scan back.
- `frictionfit next --plan` prints one task per tool and kind, with evidence grouped by session. An empty plan writes nothing to stdout and exits successfully. Use `next --all` for JSON.
- `frictionfit db export` writes out the store, each friction's evidence among it, and the cursor of its changes.
- `frictionfit changes --since <cursor>` answers what the store's writes changed after a read; `--follow` prints each as it commits.

Review the evidence with `frictionfit help report`. Printing a plan keeps the scan and leaves the tasks available. A director in a Rex pane can start a crew from the checkout root.

```sh
frictionfit next --plan | ringmaster plan --crew 'improve tool help' --plan-file -
```

The [skill](skills/frictionfit/SKILL.md) directs agents to the manual.

## Develop

One director uses Ringmaster in one directory on one branch, runs `./gate.sh` once and pushes the default branch when it passes. Keep remaining work in [GitHub issues](docs/agents/issue-tracker.md).

Only when the owner asks for a release, run `sendoff plan frictionfit`. Review the commits, version and any refusals, then run `sendoff run <plan id>`. sendoff updates the Scoop bucket after installation. Resume an interrupted release with the same plan id (ADR 0016).

`agent-cli --help` describes how the tool is built. `fixtures/` holds the session records the tests read.
