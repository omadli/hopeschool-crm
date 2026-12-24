FROM postgres:18-alpine
RUN apk add --no-cache age curl tzdata
COPY --chmod=755 backup.sh telegram.sh sorov.sh /usr/local/bin/
RUN echo '0 2 * * * /usr/local/bin/backup.sh > /proc/1/fd/1 2>&1' > /etc/crontabs/root
ENTRYPOINT []
# 9000: botdagi /backup buyrug'i, faqat ichki tarmoq
CMD ["sh", "-c", "nc -lk -p 9000 -e /usr/local/bin/sorov.sh & exec crond -f -l 8"]
