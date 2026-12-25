# Runs several scripts in one lease: batch.sh screenshots/latest.sh clipboard/clipboard.sh
for script in "$@"; do echo "=== $script"; bash "/tmp/nitfix/scripts/$script" 2>&1 | tee "$OUT/$(basename "$script" .sh).log"; done
grep -h '^FAIL\|^PASS' "$OUT"/*.log
! grep -q '^FAIL' "$OUT"/*.log
