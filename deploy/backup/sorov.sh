#!/bin/sh
# Bot so'ragan nusxa: "chat xabar topic" qatori keladi, fayl shu xabarga javob bo'lib boradi. Faqat ichki tarmoqdan.
set -eu
# shellcheck disable=SC3045 # busybox biladi
read -r -t 5 CHAT REPLY THREAD
case "$CHAT" in -*) n=${CHAT#-} ;; *) n=$CHAT ;; esac
for x in "$n" "$REPLY" "$THREAD"; do case "$x" in ''|*[!0-9]*) exit 1 ;; esac; done
exec 9>/tmp/sorov.lock
flock -n 9 || { echo band; exit 0; }
echo ok
export CHAT REPLY THREAD
exec backup.sh </dev/null >/proc/1/fd/1 2>&1
