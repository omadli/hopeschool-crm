#!/usr/bin/env bash
# Admin (rahbar) ochadi. Shu raqam bor bo'lsa, parolini yangilaydi va rahbar qiladi.
. "$(dirname "$0")/_crm.sh"
read -rp "Ism-familiya: " name
read -rp "Telefon (9 raqam, masalan 901234567): " phone
read -rsp "Parol (kamida 8 belgi, ekranda ko'rinmaydi): " p1; echo
read -rsp "Parolni takrorlang: " p2; echo
[ "$p1" = "$p2" ] || { echo "Parollar bir xil emas, qaytadan boshlang"; exit 1; }
printf '%s\n' "$p1" | dc run --rm -T migrate owner "$name" "$phone"
