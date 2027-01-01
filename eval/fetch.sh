#!/bin/sh
# Downloads the evaluation treebanks and WordNet into eval/.cache (not committed).
set -eu
cd "$(dirname "$0")"; mkdir -p .cache/wn; cd .cache
base=https://raw.githubusercontent.com/UniversalDependencies
for pair in EWT:en_ewt GUM:en_gum; do
  for split in train dev test; do
    f=${pair#*:}-$split.conllu
    [ -f "$f" ] || curl -sfL -o "$f" "$base/UD_English-${pair%%:*}/master/${pair#*:}-ud-$split.conllu"
  done
done
[ -d wn/dict ] || { curl -sfL -o wn.tgz https://wordnetcode.princeton.edu/3.0/WNdb-3.0.tar.gz; tar xzf wn.tgz -C wn; }
