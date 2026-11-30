---
description: Commit the current changes
---
Prepare a commit for the current repository. Staging is your job; the
`committer` subagent only writes the message and commits.

Commit instructions:
$ARGUMENTS

Tracked changes:
!`git status --short -uno`

Untracked files:
!`git ls-files --others --exclude-standard`

The commit instructions decide what belongs in this commit. They outrank every
default below. With no instructions, the commit covers everything in the two
lists.

1. Scope it. If the instructions name files, folders or paths, only those
   belong in this commit. Everything else in the working tree is someone
   else's work: leave it uncommitted, do not stash it, do not sweep it in
   because it happens to be dirty.
2. Ask about untracked files only when the instructions do not already answer
   it. If they do, do not ask. When you do ask, offer "Include all",
   "Skip them", and let the user name specific files, then wait for the
   answer.
3. Stage by explicit path, with `git add -- <path>...`, covering exactly the
   files the instructions or the answer selected. Never `git add -u`,
   `git add -A` or `git add .`: a scoped request must not widen because other
   files are modified.
4. Check with `git status --short` that every staged path is one you were asked
   to commit. Unstage anything else with `git restore --staged <path>` before
   you continue.
5. If nothing is staged, tell the user and stop.
6. Use the `committer` subagent. It cannot read the repository, so carry the
   intent in the prompt: "Commit the staged changes." plus one line stating
   what the user asked for. It writes the message and makes the commit. Do not
   write a commit message yourself and do not commit yourself.
