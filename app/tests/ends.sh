#!/usr/bin/env bash
# Starting it twice leaves one. The running application is asked to end, and what it has kept is deleted: what the installer does.
# Usage: ends.sh PROGRAM
set -euo pipefail
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
"$1" --data "$folder/data" & running=$!
for _ in $(seq 100); do [[ -f $folder/data/running.lock ]] && break; sleep 0.1; done
sleep 1
kill -0 "$running" || { echo "it did not start"; exit 1; }
# Started again, it only calls the one that runs, and leaves.
timeout 10 "$1" --data "$folder/data" || { echo "a second one stays, or ended with an error"; exit 1; }
kill -0 "$running" || { echo "the first one has gone"; exit 1; }
"$1" --data "$folder/data" --quit
wait "$running" || { echo "it ended with an error"; exit 1; }
# Nobody is there to be asked any more, which is just as good.
"$1" --data "$folder/data" --quit
[[ -d $folder/data ]] || { echo "ending must not delete anything"; exit 1; }
"$1" --data "$folder/data" --erase
[[ ! -e $folder/data ]] || { echo "something is left:"; find "$folder/data"; exit 1; }

# A folder `data` beside the program is used instead of the usual place.
mkdir -p "$folder/app/data" "$folder/home"
cp "$1" "$folder/app/program"
export HOME="$folder/home" XDG_DATA_HOME="$folder/home"
"$folder/app/program" & running=$!
for _ in $(seq 100); do [[ -f $folder/app/data/running.lock ]] && break; sleep 0.1; done
[[ -f $folder/app/data/running.lock ]] || { kill "$running"; echo "the folder beside the program was not used"; exit 1; }
sleep 1
"$folder/app/program" --quit
wait "$running" || { echo "it ended with an error"; exit 1; }
[[ -z $(find "$folder/home" -name log.txt) ]] || { echo "something was kept in the usual place"; exit 1; }
