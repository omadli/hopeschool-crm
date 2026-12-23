#!/usr/bin/env bash
# Dasturchiga Telegram xabar: ./telegram.sh "matn"
. "$(dirname "$0")/_crm.sh"
dc exec -T backup telegram.sh "${1:?foydalanish: ./telegram.sh \"matn\"}"
