# What interop/windows/record.sh runs our program in: windows/Dockerfile, with strace and a screen that nobody sees.
FROM stremiowt-windows

USER root
RUN apt-get update \
 && apt-get install -y --no-install-recommends strace xvfb \
 && rm -rf /var/lib/apt/lists/*
USER dev
