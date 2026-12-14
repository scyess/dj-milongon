#!/bin/sh
# PreToolUse hook on Bash: before Claude runs `git commit`, a quick check of
# the version bump (an unbumped version would only fail later, in the
# commit-msg hook). Exit code 2 blocks the commit and shows why to Claude.
#
# The real checks (formatting, lint, types, clippy, both test suites with
# their coverage minimums, the bindings) are the repository's own Git
# pre-commit hook (.githooks/pre-commit → scripts/check.mjs), which runs for
# every commit from any tool, Claude's included: no need to run them twice.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

input=$(cat)
if command -v node >/dev/null 2>&1; then
  cmd=$(printf '%s' "$input" | node "$CLAUDE_PROJECT_DIR/.claude/hooks/tool-input.mjs" command)
else
  # Without Node, look at the whole call: never let a commit through unchecked.
  cmd=$input
fi
# Only a command that runs `git commit` (or `git -C <dir> commit`), not one
# that merely mentions it in some text.
printf '%s' "$cmd" \
  | grep -Eq '(^|[;&|(]|[[:space:]])git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+commit([[:space:]]|$)' \
  || exit 0

cd "$CLAUDE_PROJECT_DIR" || exit 0

# The repository's pre-commit hook runs the checks: never skip it
# (`--no-verify`, or `-n` alone or among other one-letter options).
if printf '%s' "$cmd" | grep -Eq '(^|[[:space:]])(--no-verify|-[a-zA-Z]*n[a-zA-Z]*)([[:space:]]|$)'; then
  printf 'Commit blocked: it would skip the repository'"'"'s checks (--no-verify). Fix what they report instead; if a check is wrong, ask the owner.\n' >&2
  exit 2
fi

# Fail fast, before the Git hook's checks take a minute: every commit bumps the
# version (the commit-msg hook checks the details), so an unchanged staged
# version is wrong, unless amending.
case "$cmd" in
  *--amend*) ;;
  *)
    version_of() { git show "$1:package.json" 2>/dev/null | node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).version' 2>/dev/null; }
    staged=$(version_of "")
    head=$(version_of HEAD)
    if [ -n "$staged" ] && [ "$staged" = "$head" ]; then
      printf 'Commit blocked: the version is still %s. Run `npm run bump -- <major|minor|patch>` (as the owner said) and put the "Version: …" line in the message.\n' "$head" >&2
      exit 2
    fi
    ;;
esac

exit 0
