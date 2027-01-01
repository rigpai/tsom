# RFCs

An RFC is a design document for one decision about tsom. It is written before the code, and it stays open for review
until the owner accepts it. It gives the reasons for a change. It is not a record of what changed.

## Index

| RFC | Title | Status |
| --- | --- | --- |
| [0001](0001-a-manuscript-cites-the-corpus-by-span.md) | A manuscript cites the corpus by span | Accepted |

## Status

| Status | What it means |
| --- | --- |
| `Draft` | Under review, and not accepted |
| `Accepted` | Agreed. The work may begin |
| `Implemented` | Built. What the RFC describes is in a release, or in this repository |
| `Superseded` | Replaced by a later RFC, which its header names |
| `Rejected` | Considered and declined. The RFC stays, with the reason |

Only the owner moves an RFC to `Accepted` or `Rejected`.

## Write an RFC

1. Take the next number. Name the file `NNNN-a-short-sentence.md`, in lower case, where the sentence says what the RFC
   decides.
2. Follow the template below. Leave out a section that has nothing to say, except Summary, Problem and Proposal.
3. Add a row to the index above, with the status `Draft`.
4. Open a pull request.

When the status changes, change it in the RFC's header and in the index together.

An accepted RFC may still change. Change it in a pull request, before the code departs from it. To replace a whole
design, write a new RFC and mark the old one `Superseded`.

Refer to an RFC here as `RFC-0001`, and to one of yidam's as `yidam RFC-0045`.

## Template

```markdown
# RFC-NNNN — <Title>

- **Status:** Draft
- **Relates to:** RFC-NNNN (what this takes from it)
- **Relates to (yidam):** RFC-NNNN (what this takes from it)

## Summary

One paragraph: what changes, and why it matters to a writer or to a corpus's keeper.

## Problem

How things are now, with evidence. Name the file, the command or the measurement.

## Proposal

The design: file formats, commands, what the app shows. Number the sections, so that a review can point at one.

## What this does not touch

What stays as it is, for the reader who expects otherwise.

## Alternatives considered

Each option that was weighed, and why this one won.

## Open questions

What is not decided yet.

## Build order

The steps, in the order they are built.
```
