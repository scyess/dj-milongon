#!/bin/sh
# PreToolUse hook on Bash: before Claude runs `git commit`, require clippy and
# eslint to pass. Exit code 2 blocks the commit and shows the errors to Claude.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

cmd=$(jq -r '.tool_input.command // empty')
case "$cmd" in
  *"git commit"*) ;;
  *) exit 0 ;;
esac

cd "$CLAUDE_PROJECT_DIR" || exit 0

if ! out=$(cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --quiet -- -D warnings 2>&1); then
  printf 'Commit blocked: cargo clippy failed.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
if ! out=$(npx --no-install eslint . 2>&1); then
  printf 'Commit blocked: eslint failed.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
exit 0
