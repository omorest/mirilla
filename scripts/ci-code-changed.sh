#!/usr/bin/env bash
# Prints "code=false" when a pull request or a push only touches web/, and "code=true"
# otherwise, so CI can skip the Rust checks. When in doubt it says true.
set -euo pipefail

range=""
case "${GITHUB_EVENT_NAME:-}" in
  pull_request)
    range="$PR_BASE...$PR_HEAD"
    ;;
  push)
    # A new branch or a force push has no usable "before" commit.
    if git cat-file -e "${BEFORE:-}^{commit}" 2>/dev/null; then
      range="$BEFORE..$GITHUB_SHA"
    fi
    ;;
esac

code=true
if [ -n "$range" ]; then
  changed="$(git diff --name-only "$range" -- . ':(exclude)web')"
  [ -n "$changed" ] || code=false
fi
echo "code=$code"
