#!/usr/bin/env bash
# compose.yml dagi yangi sozlamani baza yoki nginx'ga qo'llaydi. Oddiy yangilash bularga tegmaydi.
# Sayt bir necha soniya to'xtaydi, shuning uchun qulay vaqtda ishga tushiriladi: sozlama.sh db | nginx
. "$(dirname "$0")/_crm.sh"
case "${1:-}" in db|nginx) ;; *) echo "Foydalanish: sozlama.sh db | nginx"; exit 1;; esac
dc up -d --no-deps --wait "$1"
echo "Tayyor: $1"
