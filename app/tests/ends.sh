#!/usr/bin/env bash
# The running application is asked to end, and what it has kept is deleted: what the installer does.
# Usage: ends.sh PROGRAM
set -euo pipefail
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
"$1" --data "$folder/data" & running=$!
for _ in $(seq 100); do [[ -f $folder/data/running.lock ]] && break; sleep 0.1; done
sleep 1
kill -0 "$running" || { echo "it did not start"; exit 1; }
"$1" --data "$folder/data" --quit
wait "$running" || { echo "it ended with an error"; exit 1; }
# Nobody is there to be asked any more, which is just as good.
"$1" --data "$folder/data" --quit
[[ -d $folder/data ]] || { echo "ending must not delete anything"; exit 1; }
"$1" --data "$folder/data" --erase
[[ ! -e $folder/data ]] || { echo "something is left:"; find "$folder/data"; exit 1; }
