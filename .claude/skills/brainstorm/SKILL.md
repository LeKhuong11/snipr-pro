---
name: qk-brainstorm
description: Turn an unclear request into an agreed outcome before any code is written. Reads the codebase, asks one question at a time, compares 2-3 approaches, and records the decision. Use at the start of a new feature, a redesign, or any request with real design choices.
user-invocable: true
category: workflow
---

# Brainstorm

Step 1 of the flow: **brainstorm** -> plan -> implement -> review -> fix -> git.

## Language
- Talk to the user in Vietnamese: questions, progress updates, reports, plans, and review findings.
- Write code, identifiers, code comments, commit messages, and PR titles in English.

## When to use

- A new feature, a redesign, or a request with more than one sensible approach.
- The request is missing information that changes what will be built.

Skip it for a clear bug fix, a one-line change, or a question. Go straight to
`qk-plan` when the request is already clear but large.

## Input

The user's request, plus any linked task file, issue, or document.

## Steps

1. **Read first.** Look at the code, docs, and tests related to the request
   (use the `qk-explorer` agent for a wide search). Note what already exists and
   which patterns the project uses. Do not ask what the code can answer.
2. **Restate the goal** in two or three sentences so the user can correct it.
3. **Ask, one question at a time.** Ask only what changes the result: scope,
   behavior, data, compatibility, deadline. Prefer multiple choice with your
   recommended option first. Stop asking when the answers would not change the
   design.
4. **Compare 2-3 approaches** when there is a real choice. For each, give:
   - how it works in one or two sentences;
   - the assumption it depends on most;
   - what breaks first if that assumption is wrong;
   - rough effort.
   Recommend the simplest approach that fully meets the goal. Say so plainly
   when the user's idea is already the best one.
5. **Agree on the contract** with the user:
   - Outcome: what is true when this is done.
   - Constraints: technology, compatibility, security, time.
   - Non-goals: nearby work that is out of scope.
   - Acceptance criteria: observable checks that prove it works.
6. **Write it down** when the work needs a plan (see Output). For a small task,
   a short summary in chat is enough.

## Output

`plans/reports/brainstorm-{yymmdd-hhmm}-{slug}.md`:

```markdown
# Brainstorm: <title>

## Current state
What exists today, with file paths.

## Contract
- Outcome:
- Constraints:
- Non-goals:
- Acceptance criteria:

## Approaches
| Approach | Depends on | Fails first when | Effort |

## Decision
Chosen approach and why.

## Open questions
```

## Next step

`qk-plan` with the report path. For a change of three files or fewer with no
design choice left, go to `qk-implement` directly.

## Rules

- Do not write production code in this step.
- Never claim how the code behaves without reading it.
- Do not add features the user did not ask for. Do not cut features they did.
- List unresolved questions last.
