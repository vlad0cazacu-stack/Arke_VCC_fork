#!/bin/sh
# Listează fișierele CATIA dintr-un repo public, fără să descarce conținutul (clonă parțială: doar arborele).
repo="$1"; br="$2"; d=$(mktemp -d)
out="/home/claude/eval2/trees/$(echo "$repo" | tr '/' '__').txt"
if timeout 40 git clone -q --filter=blob:none --no-checkout --depth 1 --branch "$br" "https://github.com/$repo.git" "$d/r" 2>/dev/null; then
  git -C "$d/r" ls-tree -r -l HEAD | grep -iE '\.(catpart|catproduct)$' > "$out" || true
fi
rm -rf "$d"
