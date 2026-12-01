#!/bin/sh
# Re-verify vendored freeink-sdk files against the SHA-256 table in VENDORED.md.
# Optional: FREEINK_SDK=<path to freeink-sdk checkout> also compares each file to `git show 57cd928:<source>`.
cd "$(dirname "$0")" || exit 2
fail=0; n=0
grep '^| `' VENDORED.md | while IFS='|' read -r _ file src commit sha _; do
  file=$(echo "$file" | tr -d ' `'); src=$(echo "$src" | tr -d ' `'); commit=$(echo "$commit" | tr -d ' `'); sha=$(echo "$sha" | tr -d ' `')
  got=$(shasum -a 256 "$file" | cut -d' ' -f1)
  if [ "$got" != "$sha" ]; then echo "MISMATCH $file"; echo x >> /tmp/.cv.$$; else echo "ok  $file"; fi
  if [ -n "$FREEINK_SDK" ]; then
    up=$(git -C "$FREEINK_SDK" show "$commit:$src" | shasum -a 256 | cut -d' ' -f1)
    [ "$up" = "$sha" ] || { echo "UPSTREAM DIFFERS $file vs $commit:$src"; echo x >> /tmp/.cv.$$; }
  fi
done
if [ -e /tmp/.cv.$$ ]; then rm -f /tmp/.cv.$$; echo "FAILED"; exit 1; fi
echo "all vendored files match"
