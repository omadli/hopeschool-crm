#!/usr/bin/env bash
# Telegram guruhini ulaydi. Oldin: guruhda "Topics" yoqiladi, bot admin qilinadi ("Manage topics" bilan), guruhga /start yoziladi.
. "$(dirname "$0")/_crm.sh"
touch .env; chmod 600 .env
now() { sed -n "s/^$1=//p" .env | tail -1; }
put() { local rest; rest=$(grep -v "^$1=" .env || true); printf '%s\n%s=%s\n' "$rest" "$1" "$2" > .env; }

token=$(now TELEGRAM_BOT_TOKEN)
read -rsp "Bot tokeni (ekranda ko'rinmaydi${token:+, Enter: hozirgisi qoladi}): " new; echo
token=${new:-$token}
[[ "$token" =~ ^[0-9]+:[A-Za-z0-9_-]{30,}$ ]] || { echo "Token noto'g'ri ko'rinishda"; exit 1; }
# Token buyruqlar ro'yxatida ko'rinmaydi: curl uni stdin'dan oladi.
ask() { printf 'url = "%s/bot%s/%s"\n' "${TELEGRAM_API:-https://api.telegram.org}" "$token" "$1" | curl -sS --max-time 20 -K -; }
ask getMe | grep -q '"ok":true' || { echo "Telegram bu tokenni tanimadi"; exit 1; }

echo "Bot ko'rgan guruhlar:"
ask getUpdates | grep -o '"id":-100[0-9]*,"title":"[^"]*"' | sort -u | sed 's/"id":\(-[0-9]*\),"title":"\(.*\)"/  \1  \2/' || echo "  ko'rinmadi: guruhga /start yozing. Bot ulangan bo'lsa raqamini o'zi aytadi, bo'lmasa shu skriptni qayta ishga tushiring"
group=$(now TELEGRAM_GROUP_ID)
read -rp "Guruh raqami${group:+ (Enter: $group)}: " new
group=${new:-$group}
[[ "$group" =~ ^-100[0-9]+$ ]] || { echo "Guruh raqami -100 bilan boshlanadi"; exit 1; }

site=$(now SITE_URL); site=${site:-https://crm.hopeschool.uz}
read -rp "Saytning tashqi manzili (Enter: $site): " new
site=${new:-$site}; site=${site%/}
[[ "$site" =~ ^https://[a-z0-9.-]+$ ]] || { echo "Manzil https:// bilan boshlanadi"; exit 1; }
other=$(ask getWebhookInfo | grep -o '"url":"[^"]*"' | cut -d'"' -f4 || true)
if [ -n "$other" ] && [ "$other" != "$site/api/telegram/webhook" ]; then
  echo "Bu botning xabarlarini hozir boshqa dastur oladi: $other"
  read -rp "CRM'ga o'tkazilsinmi? U dastur xabar olmay qoladi (ha/yo'q): " new
  [ "$new" = ha ] || { echo "Hech narsa o'zgarmadi"; exit 1; }
fi

until
  problem=
  ask "getChat?chat_id=$group" | grep -q '"is_forum":true' || problem="guruh sozlamasida Topics yoqilmagan yoki bot guruhda emas"
  [ -n "$problem" ] || ask "getChatMember?chat_id=$group&user_id=${token%%:*}" | grep -q '"can_manage_topics":true' || problem="botda \"Manage topics\" ruxsati yo'q (guruh, Administratorlar, bot)"
  [ -z "$problem" ]
do
  echo "Topic'lar ochilmaydi: $problem"
  read -rp "To'g'rilab Enter bosing (o'tkazib yuborish: yo'q): " new || break
  [ "$new" != "yo'q" ] || break
done

put TELEGRAM_BOT_TOKEN "$token"
put SITE_URL "$site"
put TELEGRAM_GROUP_ID "$group"
# Sayt to'xtamaydi: yangi sozlama bilan ikkinchi nusxa ko'tariladi.
./deploy.sh "$IMAGE"
for i in $(seq 15); do
  ask getWebhookInfo | grep -qF "\"url\":\"$site/api/telegram/webhook\"" && break
  [ "$i" = 15 ] && { echo "XATO: bot saytga ulanmadi. Sababi: scripts/loglar.sh api"; exit 1; }
  sleep 2
done
echo "Ulandi. Topic'lar bir daqiqa ichida ochiladi. Tekshirish: scripts/telegram.sh \"Salom\""
