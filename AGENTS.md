# Ripscope guidance

Ripscope answers cscope's searches (symbols, definitions, callees, callers, text,
egrep, files, includers, assignments), in line-oriented and one-shot mode, for C
source on Linux and Windows, from Vim, Neovim, Emacs and scripts. C only.

Start with `README.md` and `CONTRIBUTING.md`. `ARCHITECTURE.md` maps the code,
`GLOSSARY.md` defines the project's terms, and `docs/adr/` records the decisions
behind the design.

## Workflow

All changes enter `main` through a pull request that passes the required CI check,
including the maintainer's. The maintainer uses a `contrib/` branch in
`pederbe/ripscope`, and contributors use a branch in their fork.

## Checks

Run `bash scripts/check.sh` before opening a pull request. Add `--plan` to
preview the selected checks.

`cargo check --target x86_64-pc-windows-gnu --all-targets` compiles Windows-only
code on Linux. `tests/editor/README.md` describes the Vim, Neovim and Emacs checks,
and `tools/site/README.md` the website's.

All code, including tests and tools, is Rust. `tests/language_check.rs` lists the
only exceptions.

## Compatibility with cscope

Ripscope matches cscope's line protocol exactly, and every difference in what it
finds is measured against a pinned cscope release (ADR 0001, ADR 0002).
`evidence/README.md` and `docs/architecture/quality.md` describe the reference
captures, and how a change that reads C differently is shown and measured. cscope
is the yardstick, not the ceiling: Ripscope reads C correctly where cscope does not,
and shows both readings in a fixture.

## Decisions and terms

Create an ADR in `docs/adr/` only for a choice that is costly to reverse,
surprising without context and involves a real tradeoff. Update affected
decisions and add new terms to `GLOSSARY.md`.

## Project guides

- Before working with issues in `pederbe/ripscope`, read the [tracker guide](docs/agents/issue-tracker.md).
- Before assigning one of the five triage roles, read the [label guide](docs/agents/triage-labels.md).
- Before exploring or changing domain behaviour, read the [domain guide](docs/agents/domain.md).
