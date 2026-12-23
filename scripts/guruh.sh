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
ask getUpdates | grep -o '"id":-100[0-9]*,"title":"[^"]*"' | sort -u | sed 's/"id":\(-[0-9]*\),"title":"\(.*\)"/  \1  \2/' || echo "  yo'q: guruhga /start yozib, qayta ishga tushiring yoki raqamini o'zingiz yozing"
group=$(now TELEGRAM_GROUP_ID)
read -rp "Guruh raqami${group:+ (Enter: $group)}: " new
group=${new:-$group}
[[ "$group" =~ ^-100[0-9]+$ ]] || { echo "Guruh raqami -100 bilan boshlanadi"; exit 1; }

put TELEGRAM_BOT_TOKEN "$token"
put TELEGRAM_GROUP_ID "$group"
# Sayt to'xtamaydi: yangi sozlama bilan ikkinchi nusxa ko'tariladi.
./deploy.sh "$IMAGE"
echo "Ulandi. Topic'lar bir daqiqa ichida ochiladi. Tekshirish: scripts/telegram.sh \"Salom\""
