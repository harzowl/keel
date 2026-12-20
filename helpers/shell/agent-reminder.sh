#!/usr/bin/env sh
set -eu

cat <<'EOF'
Agent reminder: automated checks passed. Before reporting completion, fully re-check AGENTS.md, the rules index and every related rule file for the work in scope. This review is mandatory and exists for a reason; do not use a workaround to skip it. At the very end of your response, list every rule with - [x] if not broken or - [ ] if broken. If any rule is broken, fix it, retry, and go through all rules again.
EOF
