#!/usr/bin/env bash
# Hammasi joyidami: konteynerlar, sayt javobi, oxirgi nusxa, diskdagi joy.
. "$(dirname "$0")/_crm.sh"
echo "Versiya: $IMAGE"
dc ps --format 'table {{.Service}}\t{{.Status}}'
dc exec -T nginx wget -qO /dev/null http://127.0.0.1/api/health/ready && echo "Sayt: javob beryapti" || echo "Sayt: JAVOB YO'Q"
echo "Oxirgi nusxa: $(dc exec -T backup sh -c 'ls -t /backups/crm_*.bak /backups/crm_*.age 2>/dev/null | head -1 | xargs -r ls -lh' | grep . || echo "YO'Q")"
df -h . | awk 'NR==2 {print "Disk: " $4 " bo\047sh, " $5 " band"}'
