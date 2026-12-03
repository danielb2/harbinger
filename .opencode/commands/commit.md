---
description: Commit the current changes
---
Prepare a commit for the current repository. You stage; the `committer`
subagent writes the message and commits.

Commit instructions:
$ARGUMENTS

Tracked changes:
!`git status --short -uno`

Untracked files:
!`git ls-files --others --exclude-standard`

The commit instructions decide what belongs in this commit and outrank every
default below. With no instructions, the commit covers all tracked changes.

1. Scope: if the instructions name files, folders, or paths, commit only
   those. Leave everything else uncommitted; don't stash it or sweep it in.
2. Untracked files are never committed without asking. If any exist and the
   instructions don't name them explicitly, ask: "Include all", "Skip them",
   or let the user name specific files. Wait for the answer.
3. Stage with `git add -- <path>...`, explicit paths only. Never use
   `git add -u`, `git add -A`, or `git add .`.
4. Run `git status --short`. Unstage anything not requested with
   `git restore --staged <path>`.
5. If nothing is staged, tell the user and stop. Otherwise call the
   `committer` subagent (it can't read the repo) with this prompt: "Commit
   the staged changes." plus one line stating what the user asked for, plus:
   "Write a short subject line summarizing the change, a blank line, then
   body lines explaining what changed and why, in as much detail as the diff
   warrants."

The `committer` subagent writes the message and makes the commit; you do not.