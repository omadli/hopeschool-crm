#!/usr/bin/env bash
# Oxirgi yozuvlar: ./loglar.sh [xizmat] [nechta]. Xizmat: api (odatda), nginx, db, backup
. "$(dirname "$0")/_crm.sh"
s="${1:-api}"; [ "$s" = api ] && s=$(docker inspect -f '{{index .Config.Labels "com.docker.compose.service"}}' "$api")
dc logs --tail "${2:-100}" "$s"
