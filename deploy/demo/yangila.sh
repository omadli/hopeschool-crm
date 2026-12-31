#!/usr/bin/env bash
# Demoni yangidan to'ldiradi: ./yangila.sh [image]. Yangisi yonida tayyorlanadi, demo faqat almashish paytida bir necha soniya to'xtaydi.
# Image berilmasa, ishlab turgan haqiqiy tizimnikini oladi.
set -Eeuo pipefail
cd "$(dirname "$0")"
exec 9>.lock; if command -v flock >/dev/null; then flock -n 9 || { echo "Boshqa yangilash ketyapti"; exit 1; }; fi
IMAGE="${1:-$(docker ps --filter label=com.docker.compose.project=hopeschool-crm --format '{{.Image}}' | grep -v -e nginx -e postgres -e -backup | head -1)}"
[ -n "$IMAGE" ] || { echo "Image topilmadi"; exit 1; }
[ -s .hook ] || head -c 18 /dev/urandom | od -An -tx1 | tr -d ' \n' > .hook
HOOK=$(cat .hook); ODAM=$(id -u); export IMAGE HOOK ODAM
dc() { docker compose --profile ish "$@"; }
sql() { dc exec -T db psql -qU crm -d crm -v ON_ERROR_STOP=1 -c "$1"; }
trap 'dc logs --tail 20 toldiruvchi 2>/dev/null; dc rm -sf toldiruvchi >/dev/null 2>&1; echo "XATO: demo yangilanmadi, eskisi qoldi"' ERR

mkdir -p soat; echo '+0' > soat/vaqt
dc up -d --wait db
dc up -d --force-recreate telegram
sql 'DROP DATABASE IF EXISTS demo_yangi WITH (FORCE)'; sql 'CREATE DATABASE demo_yangi'
dc run --rm -T ish migrate
printf 'demo-parol-1\n' | dc run --rm -T ish owner "Nodir Rahmonov" 900000001
dc build -q toldiruvchi
dc up -d --wait toldiruvchi
dc run --rm -T toldir
dc rm -sf toldiruvchi >/dev/null
dc stop api >/dev/null 2>&1 || true
sql 'DROP DATABASE IF EXISTS demo WITH (FORCE)'; sql 'ALTER DATABASE demo_yangi RENAME TO demo'
dc up -d --wait api
echo "Demo tayyor: $IMAGE"
