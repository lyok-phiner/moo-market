# Phase NNN: <Short Title>

## Problem statement

What specific problem does this phase solve?

## Current baseline behavior

What does the daemon do today? Reference `docs/daemon_operational_baseline.md` invariants.

## Proposed behavior

What will the daemon do after this phase?

## Affected files/modules

List files and modules that will be added, modified, or removed.

## OpenD official documentation references

If this phase touches OpenD protocol IDs, fields, or API behavior, provide:

- Link to official documentation or verified source.
- Confirmed protocol ID(s).
- Confirmed field meanings.
- Any version-specific notes.

If no protocol/API changes are involved, state "None."

## Runtime verification plan

Describe the runtime tests that will be performed:

- Normal daemon session.
- Diagnostic force-fail session (if startup feed behavior changes).
- K-line verification (symbols and periods).
- Any change-specific verification.

## Tests/guards to add or update

Describe any new tests or guards.

## Rollback/fallback considerations

What happens if the change needs to be reverted? Are there config flags or feature gates?

## Report path

`reports/phase-NNN-<short-topic>-report.md`

## Completion checklist

- [ ] `code/AGENTS.md` read
- [ ] Proposal reviewed
- [ ] Implementation complete
- [ ] Tests pass
- [ ] Quality gates pass
- [ ] Runtime verification documented
- [ ] Report written
- [ ] Changes committed
- [ ] `git status --short` clean
