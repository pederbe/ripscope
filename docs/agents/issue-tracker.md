# Issue tracker: GitHub

Before any public write or edit, follow the [public content and editing rules](../../CONTRIBUTING.md#public-issues-and-pull-requests). Use only the template's sections and keep working notes in private records.

Issues live in GitHub Issues in `pederbe/ripscope`. Use the `gh`
CLI with `--repo pederbe/ripscope` on issue commands.

Read the issue, labels and discussion before acting. Use the [triage guide](triage-labels.md) for state labels.

## Parent tickets and blockers

A wayfinding map is one issue labelled `wayfinder:map`. Its child tickets use
`wayfinder:research`, `wayfinder:prototype`, `wayfinder:grilling` or `wayfinder:task`.
Use GitHub sub-issues for parent-child relationships and native issue dependencies
for blocking relationships. If unavailable, use a task list in the parent and
`Part of #<parent>` and `Blocked by: #<number>` lines in the child.

Read blocker states before taking a ticket. A ticket is unblocked only when all
its blockers are closed; readiness does not choose the next work. Follow the
maintainer's priorities.

## Pull requests as a triage surface

**PRs as a request surface: no.**
