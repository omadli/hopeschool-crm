# Faqat demoni to'ldirish uchun: serverning soatini surish mumkin bo'lgan nusxa. Odamlar ochadigan demo oddiy image'da ishlaydi.
ARG IMAGE
FROM $IMAGE
USER root
RUN apt-get update && apt-get install -y --no-install-recommends faketime && rm -rf /var/lib/apt/lists/* && ln -s "$(find /usr/lib -name libfaketime.so.1)" /libfaketime.so
USER crm
ENV LD_PRELOAD=/libfaketime.so FAKETIME_TIMESTAMP_FILE=/soat/vaqt FAKETIME_NO_CACHE=1 FAKETIME_DONT_FAKE_MONOTONIC=1
