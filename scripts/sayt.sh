#!/usr/bin/env bash
# hopeschool.uz bilan umumiy kalit. Bor bo'lsa almashtirmaydi: yangisi kerak bo'lsa, avval .env dan o'chiriladi.
. "$(dirname "$0")/_crm.sh"
touch .env; chmod 600 .env
if ! grep -q '^SITE_KEY=.' .env; then
  rest=$(grep -v '^SITE_KEY=' .env || true)
  printf '%s\nSITE_KEY=%s\n' "$rest" "$(openssl rand -hex 32)" > .env
fi
# Sayt to'xtamaydi: yangi sozlama bilan ikkinchi nusxa ko'tariladi.
./deploy.sh "$IMAGE"
echo "Tayyor. Kalit deploy/.env ichida (SITE_KEY). Saytning .env fayliga CRM_KEY nomi bilan yoziladi."
