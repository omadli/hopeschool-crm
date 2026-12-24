#!/usr/bin/env bash
# Uzilishsiz yangilash: ./deploy.sh <image>
# Yangi 2 nusxa ko'tariladi, sog'lom bo'lsa nginx ularga o'tadi, eskilari so'rovini tugatib o'chadi.
# Xato bo'lsa, eskisi ishlayveradi. Ortga qaytish: oldingi image bilan yana shu buyruq.
set -Eeuo pipefail
cd "$(dirname "$0")"
export IMAGE="${1:?foydalanish: ./deploy.sh <image>}"
exec 9>.lock; if command -v flock >/dev/null; then flock -n 9 || { echo "Boshqa yangilash ketyapti"; exit 1; }; fi

dc() { docker compose --profile blue --profile green --profile ish "$@"; }
mkdir -p nginx/live
old=$(grep -o 'api-[a-z]*' nginx/live/upstream.conf 2>/dev/null | head -1 || true)
new=api-blue; [ "$old" = api-blue ] && new=api-green
point() { { printf 'upstream crm {\n  zone crm 64k;\n'; printf '  server %s:8080 resolve;\n' "$@"; printf '  keepalive 32;\n}\n'; } > nginx/live/upstream.conf; }
reload() { dc exec -T nginx nginx -t -q -c /crm/nginx.conf && dc exec -T nginx nginx -c /crm/nginx.conf -s reload; }
undo() {
  echo "XATO: yangi versiya qo'yilmadi, eskisi ishlayapti: ${old:-hali versiya yoq}"
  dc logs --tail 30 "$new" || true
  if [ -n "$old" ]; then point "$old"; dc exec -T nginx nginx -c /crm/nginx.conf -s reload || true; else rm -f nginx/live/upstream.conf; fi
  dc rm -sf "$new" >/dev/null || true
}
trap undo ERR

# Ishlab turgan baza va nginx hech qachon qayta yaratilmaydi: sozlamasi o'zgargan bo'lsa ham sayt to'xtamaydi.
dc up -d --wait --no-recreate db
# Yuklash tarmoq uzilsa qayta uriniladi. Serverning o'zida yig'ilgan image (mashq) yuklanmaydi.
if ! docker image inspect "$IMAGE" "$IMAGE-backup" >/dev/null 2>&1; then
  for i in 1 2 3; do dc pull -q "$new" backup && break; [ "$i" = 3 ] && false; sleep 5; done
fi
# Oldingi versiyaga qaytilganda bazada unga notanish jadvallar bo'ladi. Migratsiya faqat qo'shgani uchun ular xalaqit bermaydi.
out=$(dc run --rm -T migrate 2>&1) || case "$out" in
  *"but its file is missing"*) echo "Bazada yangiroq versiyaning jadvallari bor: ortga qaytilyapti" ;;
  *) echo "$out"; false ;;
esac
dc up -d --no-deps --wait --wait-timeout 90 --scale "$new=2" "$new"
# Avval ikkalasi birga: nginx yangi nomning manzilini topguncha eskisi javob beradi. Birdan o'tilsa, shu lahzada 502 chiqadi.
if [ -n "$old" ]; then point "$old" "$new"; else point "$new"; fi
dc up -d --no-deps --no-recreate nginx
# Birinchi o'rnatishda nginx hali turib ulgurmagan bo'ladi.
dc exec -T nginx sh -c 'for i in $(seq 100); do [ -s /run/nginx.pid ] && exit 0; sleep 0.1; done; exit 1'
reload
if [ -n "$old" ]; then sleep 5; point "$new"; reload; fi
for i in 1 2 3 4 5; do
  dc exec -T nginx wget -qO /dev/null http://127.0.0.1/api/health/ready && break
  [ "$i" = 5 ] && false; sleep 1
done
trap - ERR
# nginx'ning eski jarayoni ochiq ulanishlarni tugatguncha eski nusxalarga so'rov yuboradi: avval u chiqib ketsin.
dc exec -T nginx sh -c 'for i in $(seq 60); do pgrep -f "[s]hutting down" >/dev/null || exit 0; sleep 0.5; done' || true
[ -z "$old" ] || dc rm -sf "$old"
dc up -d --no-deps backup
echo "Tayyor: $new, $IMAGE"
for s in db nginx; do
  now=$(docker inspect -f '{{index .Config.Labels "com.docker.compose.config-hash"}}' "$(dc ps -q "$s")")
  [ "$now" = "$(dc config --hash "$s" | awk '{print $2}')" ] || echo "Eslatma: $s sozlamasi o'zgargan, qulay vaqtda qo'llang: scripts/sozlama.sh $s"
done
