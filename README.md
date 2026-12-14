# frictionfit

`frictionfit` finds where AI agents read a tool's source to learn what the tool's help should have said. It reads this host's Claude Code (`~/.claude/projects`) and `agy` (`~/.gemini/antigravity-cli/brain`) session records after the fact, never refuses anything, and answers each tool's frictions by key (`<tool>:<file>`), so the tool's help can grow to hold what was missing.

It also finds missed tools, sessions that should have chosen a tool and did not, so the tool's when-to-use sentence (its skill's `description`) can say what people ask. A tool is a checkout of this host's factorium; the words are [GLOSSARY.md](GLOSSARY.md)'s, the design [docs/adr/](docs/adr/).

## Install

```sh
brew install sunfmin/tap/frictionfit
frictionfit init
```

A host starts it with these two, once: `init` keeps the time it began, and scans start from then. On mac-studio its checkout's `[idle]` in [factorium.toml](factorium.toml) then runs `frictionfit next --all` daily, after the fits' tasks.

## Use

`frictionfit --help` is the manual, and its only copy: it lists every command, and `frictionfit <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout.

- `frictionfit init` begins it on a host: scans start from then.
- `frictionfit doctor` scans what was added since the last scan and answers each tool's recent frictions; `--since <date>` scans back by hand.
- `frictionfit next --all` files each tool's new frictions as one friction report on its checkout, or comments them on its open one (one open report per tool); `--dry-run` answers the plan.
- `frictionfit db export` writes out the store, each friction's evidence among it, and the cursor of its changes.
- `frictionfit changes --since <cursor>` answers what the store's writes changed after a read; `--follow` prints each as it commits.

An agent that works with the tool is sent to its help by [the skill](skills/frictionfit/SKILL.md).

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`. `fixtures/` holds the session records the tests read.
