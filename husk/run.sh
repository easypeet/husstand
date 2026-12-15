#!/bin/sh
# Starter Husk og melder appen til Home Assistant, så integrasjonen finner den selv.
set -eu

HUSK_TOKEN="$(jq -r '.api_token // empty' /data/options.json 2>/dev/null || true)"
export HUSK_TOKEN

announce() {
    i=0
    until /usr/bin/husk health; do
        i=$((i + 1))
        [ "$i" -lt 30 ] || return 0
        sleep 1
    done
    body="$(jq -nc --arg host "$(hostname)" --arg token "$1" \
        '{service: "husk", config: {host: $host, port: 8099, token: $token}}')"
    if curl -fsS -m 20 -o /dev/null -X POST \
        -H "Authorization: Bearer ${SUPERVISOR_TOKEN:-}" -H "Content-Type: application/json" \
        -d "$body" http://supervisor/discovery; then
        echo "Meldt til Home Assistant"
    else
        echo "Kunne ikke melde appen til Home Assistant. Legg til integrasjonen Husk manuelt."
    fi
}

# Hentes før serveren starter, så de to ikke oppretter databasen samtidig.
token="$(/usr/bin/husk token)"
announce "$token" &
exec /usr/bin/husk
