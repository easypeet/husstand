#!/bin/sh
# Flere prosesser som oppretter databasen samtidig, skal få samme token og ingen feil.
d=$(mktemp -d); b="$(dirname "$0")/../husk/target/release/husk"
for i in 1 2 3 4 5 6 7 8; do HUSK_DB="$d/h.db" "$b" token > "$d/t$i" 2> "$d/e$i" & done; wait
[ "$(cat "$d"/t* | sort -u | wc -l)" = 1 ] && [ -z "$(cat "$d"/e*)" ] && echo ok || { cat "$d"/t* "$d"/e*; exit 1; }
