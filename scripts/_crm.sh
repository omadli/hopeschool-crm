# shellcheck shell=bash
# Umumiy qism: ishlab turgan CRM'ni topadi. O'zi alohida ishga tushirilmaydi.
set -Eeuo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../deploy"
project="${PROJECT:-hopeschool-crm}"
api=$(docker ps -q --filter "label=com.docker.compose.project=$project" --filter name=api- | head -1)
[ -n "$api" ] || { echo "CRM ishlamayapti ($project)"; exit 1; }
IMAGE=$(docker inspect -f '{{.Config.Image}}' "$api"); export IMAGE
dc() { docker compose --profile blue --profile green --profile ish "$@"; }
