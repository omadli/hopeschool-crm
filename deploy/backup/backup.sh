#!/bin/sh
# Baza nusxasi: olinadi, sinov bazasiga tiklab ko'riladi, shifrlanadi, 30 kun saqlanadi.
# Ochish kaliti serverda yo'q, tiklash: age -d -i kalit.txt nusxa.bak | pg_restore -d crm
set -eu
umask 077
day=$(date +%d.%m.%Y) clock=$(date +%H:%M); stamp=${day}_$(echo $clock | tr : -)
tmp=$(mktemp -d); check="tekshiruv_$$"
done=; end() {
  dropdb --if-exists --force "$check" || true; rm -rf "$tmp"
  [ -n "$done" ] || telegram.sh "Hope School CRM: baza nusxasi OLINMADI. Serverda: scripts/loglar.sh backup" || true
}
trap end EXIT

pg_dump -Fc -d crm -f "$tmp/db"
createdb "$check"
pg_restore --exit-on-error --no-owner -d "$check" "$tmp/db"
rows="select (select count(*) from seaql_migrations) || ' ' || (select count(*) from account) || ' ' || (select count(*) from audit)"
got=$(psql -qtA -d "$check" -c "$rows")
# Nusxa olinayotganda yangi yozuv qo'shilishi mumkin, shuning uchun tenglik emas, bo'sh emasligi tekshiriladi.
case "$got" in 0*|*' 0 '*) echo "XATO: tiklangan nusxa bo'sh ($got)"; exit 1;; esac

age -r "$BACKUP_KEY" -o "/backups/.$stamp" "$tmp/db"
mv "/backups/.$stamp" "/backups/crm_$stamp.bak"
find /backups \( -name 'crm_*.bak' -o -name 'crm_*.age' \) -mtime +30 -delete
echo "Nusxa tayyor: crm_$stamp.bak, $(stat -c %s "/backups/crm_$stamp.bak") bayt, tiklab tekshirildi ($got)"
done=1
# Serverdan tashqarida ham bitta nusxa tursin. Fayl shifrlangan.
[ -z "${TELEGRAM_BOT_TOKEN:-}" ] || telegram.sh "Baza nusxasi (parollangan), $day $clock" "/backups/crm_$stamp.bak"
