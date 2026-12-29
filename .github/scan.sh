#!/usr/bin/env bash
# Waits for the VirusTotal analyses in $ANALYSIS (`file=url,file=url`) and fails if an engine flags a file.
set -euo pipefail
IFS=',' read -ra pairs <<< "$ANALYSIS"
[ "${#pairs[@]}" -gt 0 ]
flagged=0
for pair in "${pairs[@]}"; do
  id=$(sed -E 's#.*/file-analysis/([^/]+).*#\1#' <<< "${pair#*=}")
  for _ in $(seq 30); do
    # The free key allows four requests a minute.
    sleep 30
    report=$(curl -sSf -H "x-apikey: $VT_API_KEY" "https://www.virustotal.com/api/v3/analyses/$id")
    status=$(jq -r .data.attributes.status <<< "$report")
    [ "$status" = completed ] && break
  done
  [ "$status" = completed ] || { echo "::error::VirusTotal did not finish"; exit 1; }
  echo "$(basename "${pair%%=*}"): $(jq -c .data.attributes.stats <<< "$report")"
  # An engine that did not answer has not said that the file is clean.
  jq -r '.data.attributes.results[] | select(.category == "timeout" or .category == "failure") | "  \(.engine_name): no answer"' <<< "$report"
  bad=$(jq -r '.data.attributes.results[] | select(.category == "malicious" or .category == "suspicious") | "  \(.engine_name): \(.result)"' <<< "$report")
  [ -z "$bad" ] || { echo "$bad"; flagged=1; }
done
exit $flagged
