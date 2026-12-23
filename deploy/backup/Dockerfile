FROM postgres:18-alpine
RUN apk add --no-cache age curl tzdata
COPY --chmod=755 backup.sh telegram.sh /usr/local/bin/
RUN echo '0 2 * * * /usr/local/bin/backup.sh > /proc/1/fd/1 2>&1' > /etc/crontabs/root
ENTRYPOINT []
CMD ["crond", "-f", "-l", "8"]
