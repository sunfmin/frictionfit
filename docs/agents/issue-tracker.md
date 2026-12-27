# Work and issues

Use GitHub issues for work that will outlive the crew.

- Find or inspect work with `gh issue list` and `gh issue view <number>` in this checkout.
- Record deferred work with `gh issue create`. Include evidence, blockers and the check that would show it is done. Add progress with `gh issue comment <number>`.

A director in a Rex pane uses `ringmaster start` for another agent or pipes `frictionfit next --plan` to `ringmaster plan --crew 'improve tool help' --plan-file -`. Workers use `ringmaster ask` for decisions and `ringmaster done` to report. Review activity with `ringmaster log` or `ringmaster changes --since <cursor>`. A service can print a plan for a director. It never starts workers.
