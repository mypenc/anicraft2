#!/usr/bin/env bash
# usage: GH_TOKEN=... scripts/wait.sh owner/repo sha
url="https://api.github.com/repos/$1/actions/runs?head_sha=$2"
for _ in $(seq 1 ${TRIES:-90}); do
    out=$(curl -s -H "Authorization: Bearer $GH_TOKEN" "$url" | python3 -c 'import json,sys
r=json.load(sys.stdin).get("workflow_runs",[])
r=[x for x in r if x["name"]==sys.argv[1]]
if r: print(r[0]["status"],r[0]["conclusion"],r[0]["html_url"])' "${3:-mesh3d}")
    case $out in completed*) echo "$out"; [[ $out == "completed success"* ]]; exit;; esac
    sleep 10
done
echo "timeout: $out"; exit 2
