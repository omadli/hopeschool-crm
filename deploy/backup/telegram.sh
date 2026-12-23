#!/bin/sh
# Dasturchiga xabar yoki fayl: telegram.sh "matn" [fayl]. Token buyruqlar ro'yxatida ko'rinmaydi: curl uni stdin'dan oladi.
set -eu
[ -n "${TELEGRAM_BOT_TOKEN:-}" ] && [ -n "${ADMIN_CHAT_ID:-}" ] || { echo "Telegram sozlanmagan: deploy/.env da TELEGRAM_BOT_TOKEN va ADMIN_CHAT_ID"; exit 3; }
if [ -n "${2:-}" ]; then set -- "$1" sendDocument caption --form "document=@$2"; else set -- "$1" sendMessage text; fi
text=$1 method=$2 field=$3; shift 3
if ! out=$(printf 'url = "%s/bot%s/%s"\n' "${TELEGRAM_API:-https://api.telegram.org}" "$TELEGRAM_BOT_TOKEN" "$method" |
  curl -sS --fail-with-body --retry 3 --max-time 120 -K - --form-string "chat_id=$ADMIN_CHAT_ID" --form-string "$field=$text" "$@"); then
  echo "Telegram'ga ketmadi: $out"; exit 1
fi
echo "Telegram'ga yuborildi"
