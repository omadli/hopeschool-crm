#!/usr/bin/env bash
# CI kaliti serverda faqat shu faylni ishga tushira oladi (~/.ssh/authorized_keys: command="/home/hopeschool/ci.sh",restrict).
# Kalit o'g'irlansa ham, asosiy koddagi biror commitni qo'yishdan boshqa ish qilolmaydi.
set -Eeuo pipefail
sha="${SSH_ORIGINAL_COMMAND:-}"
[[ "$sha" =~ ^[0-9a-f]{40}$ ]] || { echo "Commit raqami kerak"; exit 1; }
cd "${APP:-$HOME/crm}"
git fetch -q origin main
git merge-base --is-ancestor "$sha" origin/main || { echo "Bu commit asosiy kodda yo'q"; exit 1; }
git checkout -q --detach "$sha"
repo=ghcr.io/omadli/hopeschool-crm
./deploy/deploy.sh "$repo:$sha"
# Oxirgi 3 versiya ortga qaytish uchun qoladi. Boshqa loyihalarning image'lariga tegilmaydi.
docker images "$repo" --format '{{.Repository}}:{{.Tag}}' | grep -v -- '-backup$' | tail -n +4 | while read -r i; do docker rmi "$i" "$i-backup" >/dev/null 2>&1 || true; done
