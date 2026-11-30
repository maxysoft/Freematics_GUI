#!/usr/bin/env bash
# Runs one command under a repo-wide lock so only one Docker toolchain build
# runs at a time. Usage: scripts/test.sh app|fw|fwbuild|<command...>
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .audit
COMPOSE=(docker compose -f docker-compose.yml -f docker-compose.dns.yml)
case "${1:-}" in
  app) cmd=("${COMPOSE[@]}" run --rm dev bash -c 'set -o pipefail; rc=0; npx vitest run 2>&1 | grep -E "Test Files|Tests |FAIL" | head -n 20 || rc=1; n=$(npx tsc --noEmit 2>&1 | grep -c "error TS"); echo "tsc errors: $n"; [ "$n" = 0 ] || rc=1; (cd src-tauri && cargo test 2>&1 | grep -E "^test result|panicked|^error|FAILED" | head -n 40) || rc=1; exit $rc') ;;
  fw) cmd=("${COMPOSE[@]}" run --rm firmware bash -c 'set -eo pipefail; for f in test/*_test.cpp; do t=$(basename "$f" .cpp); g++ -std=c++17 -I test -I overlay "$f" -o "/tmp/$t"; "/tmp/$t" 2>&1 | tail -n 3; done') ;;
  fwbuild) cmd=("${COMPOSE[@]}" run --rm firmware bash -c 'set -o pipefail; bash build.sh 2>&1 | grep -E "RAM:|Flash:|SUCCESS|FAILED|error:|Error" | head -n 40') ;;
  *) cmd=("$@") ;;
esac
exec flock -w 540 .audit/test.lock "${cmd[@]}"
