---
description: Commit the current changes
---
commit the current repo

Commit instructions / files to commit (if empty do all):
$ARGUMENTS

Tracked changes:
!`git status --short -uno`

Untracked files:
!`git ls-files --others --exclude-standard`

1. Don't commit Untracked files unless the instructions has them. Instead, ask: "Include all", "Skip them", or let the user name specific files. Wait for the answer.
2. commit with `git commit -m '<message>' <files ...>. for message have a short one-line summary with like fix(type): explanation followed by newline and a summary of the changes. you know how to use git.