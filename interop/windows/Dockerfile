# What interop/windows/room.sh runs the original's Windows program in: windows/Dockerfile, with a .NET Framework.
FROM stremiowt-windows

USER root
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl python3 xz-utils \
 && rm -rf /var/lib/apt/lists/*
# Wine's own .NET, free software, in the version that this Wine asks for. Microsoft's would need its licence.
ADD --checksum=sha256:fd772219aacf46b825fa891a647af4a9ddf8439320101c231918b2037bf13858 https://dl.winehq.org/wine/wine-mono/9.4.0/wine-mono-9.4.0-x86.tar.xz /tmp/mono.tar.xz
RUN mkdir -p /usr/share/wine/mono && tar -xJf /tmp/mono.tar.xz -C /usr/share/wine/mono && rm /tmp/mono.tar.xz
USER dev

ENV WINEDLLOVERRIDES=mshtml=
RUN rm -rf ~/.wine && wineboot --init && wineserver --wait

# The original's own window ends without a font.
USER root
RUN apt-get update \
 && apt-get install -y --no-install-recommends fonts-liberation libfontconfig1 libfreetype6 \
 && rm -rf /var/lib/apt/lists/*
USER dev
