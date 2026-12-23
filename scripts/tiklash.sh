#!/usr/bin/env bash
# Nusxani tiklaydi. Maxfiy kalit serverga qo'yilmaydi, fayl o'z kompyuteringizda ochilib, shu yerga uzatiladi:
#   age -d -i kalit.txt crm_....age | ssh SERVER sudo -u hopeschool /home/hopeschool/crm/scripts/tiklash.sh
# Shu holda faqat yoniga tiklab, ichini sanab beradi. Ishlab turgan baza o'rniga qo'yish uchun: --almashtir
# Almashtirilgan eski baza o'chmaydi, crm_eski_... nomi bilan qoladi.
. "$(dirname "$0")/_crm.sh"
[ -t 0 ] && { echo "Ochilgan nusxani uzating: age -d -i kalit.txt nusxa.age | ... tiklash.sh"; exit 1; }
stamp=$(date +%Y%m%d_%H%M%S); new="crm_tiklangan_$stamp"
db() { dc exec -T db "$@"; }
sql() { db psql -qtA -v ON_ERROR_STOP=1 -U crm -d "$1" -c "$2" </dev/null; }
sql postgres "create database $new"
undo() { echo "XATO: tiklanmadi, ishlab turgan baza o'z joyida"; sql postgres "alter database crm allow_connections true"; sql postgres "drop database if exists $new with (force)"; }
trap undo ERR
db pg_restore --exit-on-error --no-owner -U crm -d "$new"
sql "$new" "select 'O''quvchi: ' || (select count(*) from student) || ', xodim: ' || (select count(*) from staff) || ', oxirgi amal: ' || coalesce((select max(at)::text from audit), 'yo''q')"
[ "${1:-}" = --almashtir ] || { trap - ERR; echo "Yoniga tiklandi: $new. O'rniga qo'yish uchun --almashtir bilan qayta yurgizing"; exit 0; }
db psql -q -v ON_ERROR_STOP=1 -U crm -d postgres <<SQL
alter database crm allow_connections false;
select pg_terminate_backend(pid) from pg_stat_activity where datname = 'crm' \g /dev/null
begin;
alter database crm rename to crm_eski_$stamp;
alter database $new rename to crm;
commit;
SQL
trap - ERR
# Nusxa eski versiyadan bo'lsa, yetishmagan jadvallar qo'shiladi.
dc run --rm -T migrate </dev/null
echo "Tayyor. Eski baza saqlandi: crm_eski_$stamp"
