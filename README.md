# frictionfit

`frictionfit` is a command-line tool whose first reader is an AI agent. Say here, in a sentence or two, what it does and for whom.

## Install

```sh
brew install sunfmin/tap/frictionfit
```

## Use

`frictionfit --help` is the manual, and its only copy: it lists every command, and `frictionfit <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `frictionfit doctor` says whether this machine can run it.

What it is built to do besides:

- It keeps what it records in a database of its own, and `frictionfit db export` writes it out.
- A command reads another's answer: `frictionfit add <text> | frictionfit get -`.

An agent that works with the tool is sent to its help by [the skill](skills/frictionfit/SKILL.md).

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`.
