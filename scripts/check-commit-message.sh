#!/bin/sh
# Check that commit messages follow Conventional Commits (https://www.conventionalcommits.org).
# The rule lives here only: the git hook and CI both call this script.
#
#   scripts/check-commit-message.sh --message "feat: snap to a window"
#   scripts/check-commit-message.sh --file .git/COMMIT_EDITMSG      (the commit-msg hook)
#   scripts/check-commit-message.sh --range main..HEAD               (every commit in a range)
#
# The types are the ones cliff.toml knows how to file in the changelog.
set -eu

TYPES='feat|fix|perf|refactor|docs|test|ci|build|style|chore'
PATTERN="^($TYPES)(\([a-z0-9._/-]+\))?!?: [^ ].*"
# Messages git writes by itself.
GENERATED='^(Merge |Revert "|fixup! |squash! |amend! )'

check() {
    subject=$1
    if printf '%s\n' "$subject" | grep -Eq "$GENERATED"; then
        return 0
    fi
    if printf '%s\n' "$subject" | grep -Eq "$PATTERN"; then
        return 0
    fi
    cat >&2 <<MSG
error: this commit message doesn't follow Conventional Commits:

    $subject

It must look like "type: description" or "type(scope): description", for example:

    feat: snap the region to a window
    fix(toolbar): keep the menu inside the screen

Types: $(printf '%s' "$TYPES" | sed 's/|/, /g'). Details in CONTRIBUTING.md.
MSG
    return 1
}

case "${1:-}" in
--message)
    check "$2"
    ;;
--file)
    # The subject is the first line that isn't a comment.
    check "$(grep -v '^#' "$2" | head -n 1)"
    ;;
--range)
    failed=0
    for commit in $(git rev-list "$2"); do
        check "$(git log -1 --format=%s "$commit")" || failed=1
    done
    exit "$failed"
    ;;
*)
    echo "usage: $0 --message TEXT | --file PATH | --range A..B" >&2
    exit 2
    ;;
esac
