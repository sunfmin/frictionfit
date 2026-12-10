# A survey is no friction

Some sessions read many checkouts alike: one repo's `factorium.toml` beside another's, one grep over ten repos' gate scripts to find a tool's callers. They read each checkout as data. No help of the checkouts read could spare it, since the file is where those facts live, and a copy in help would be a second home that drifts: a checkout filed such a report, grew its help with unrelated facts, and the report came back.

So, as with ADR 0005's rules, a read of a tool is no friction when it is a survey:

- **The same file of several checkouts, in one session**: the store holds the same file under two tools.
- **Several checkouts in one tool call**, a library among them or the checkout the session works on: the scan keeps, in `surveyed`, each checkout a record line of frictions read when it read several. A library has no friction rows, so the tools' frictions alone would miss a grep of a library and a tool for the library's callers.
- **A checkout's configuration**, wherever it is read from: `factorium.toml`, `truefit.toml`, `slimfit.toml`, `docfit.toml`, `gate.sh`, and each script the `[gate]` commands of the tool's checkout's `factorium.toml` run, with each script of the checkout one of those runs in turn (factorium's `gate.sh` runs its models/margin.sh): what the gate does is the repo's, not how to use the tool.

A read of one checkout's other files counts, whether its help ran first or not, a script no gate runs among them.

## Considered Options

- **A survey only by a worker of another checkout**: a survey reads as data whoever runs it, and a session in the tool's own repository makes no friction already.
- **The checkouts of one call counted from the tools' frictions alone**: the store keeps no friction of a library, nor of a tool the session works on, so a call over one of them and one tool looked like a read of that tool.
- **Help that says what each repo's configuration holds**: the second home that drifts.
