#!/bin/sh
# PostToolUse hook: format the file Claude just edited or wrote.
# Formatting failures never block the edit; they are just reported.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

file=$(jq -r '.tool_input.file_path // empty')
[ -z "$file" ] || [ ! -f "$file" ] && exit 0

case "$file" in
  */node_modules/*|*/target/*|*/dist/*) exit 0 ;;
  *.rs)
    rustfmt --edition 2024 "$file" 2>&1 || echo "rustfmt failed on $file" >&2 ;;
  *.ts|*.tsx|*.js|*.jsx|*.css|*.json|*.html|*.md)
    cd "$CLAUDE_PROJECT_DIR" && npx --no-install prettier --write --log-level warn "$file" \
      || echo "prettier failed on $file" >&2 ;;
esac
exit 0
