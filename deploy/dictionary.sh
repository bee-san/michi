#!/usr/bin/env bash
# Puts the dictionary in place that Michi counts words with: SudachiDict core of
# 15 October 2026, 202 MB. Running it again changes nothing.
# Licences: Apache-2.0, with UniDic (BSD) and NEologd (Apache-2.0) inside. They
# are kept next to it.
set -euo pipefail
VERSION=20261015
SUM=5cf5cb7f1ea943a988e2fb5d285a9a8b3538861faefa7a2604c2cd18c387f503
PLACE=${1:-${XDG_DATA_HOME:-$HOME/.local/share}/michi/dictionary}
NAME=sudachi-dictionary-$VERSION
if [ -e "$PLACE/system_core.dic" ] && [ "$(cat "$PLACE/version" 2>/dev/null)" = "$VERSION" ]; then
  echo "The dictionary $VERSION is there."
  exit 0
fi
mkdir -p "$PLACE"
WORK=$(mktemp -d "$PLACE/new.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
curl -fsSL --retry 3 -o "$WORK/core.zip" \
  "https://github.com/WorksApplications/SudachiDict/releases/download/v$VERSION/$NAME-core.zip"
echo "$SUM  $WORK/core.zip" | sha256sum --check --quiet
python3 -I -m zipfile -e "$WORK/core.zip" "$WORK"
rm "$WORK/core.zip"
chmod 644 "$WORK/$NAME"/*
mv "$WORK/$NAME/LEGAL" "$WORK/$NAME"/LICENSE* "$PLACE/"
mv "$WORK/$NAME/system_core.dic" "$PLACE/system_core.dic"
echo "$VERSION" > "$PLACE/version"
echo "The dictionary $VERSION is in $PLACE. Restart Michi to use it."
