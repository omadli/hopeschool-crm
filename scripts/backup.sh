#!/usr/bin/env bash
# Bazadan hozir nusxa oladi. Bot sozlangan bo'lsa, dasturchiga Telegram'dan ham yuboradi.
. "$(dirname "$0")/_crm.sh"
dc exec -T backup backup.sh
