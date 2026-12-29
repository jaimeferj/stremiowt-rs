# What interop/windows/stremio.sh runs the real Stremio 5 for Windows in: Wine 11, Microsoft's WebView2 and the app.
# For this computer only: neither Microsoft's licence nor Stremio's lets us hand this image on, so never push it anywhere.
FROM debian:trixie-slim

# The app is unpacked, not installed: its installer is a 32-bit program, and this Wine only runs 64-bit ones.
# innoextract doesn't know this installer's version yet; the patch adds it.
COPY innoextract.patch /tmp/
RUN tools='g++ cmake make patch libboost-date-time-dev libboost-filesystem-dev libboost-iostreams-dev libboost-program-options-dev liblzma-dev libbz2-dev zlib1g-dev' \
 && fetch() { curl -fsSL -o "$1" "$2" && echo "$3  $1" | sha256sum --check; } \
 && apt-get update && apt-get install -y --no-install-recommends ca-certificates curl $tools \
 && mkdir /tmp/work && cd /tmp/work \
 && fetch source.tar.gz https://github.com/dscharrer/innoextract/archive/6e9e34ed0876014fdb46e684103ef8c3605e382e.tar.gz \
      4d885b27e452dcb137a9d97736b19478447f172bcfed1aa98d80138e9a4c08ae \
 && fetch setup.exe https://dl.strem.io/stremio-shell-ng/v5.0.31/StremioSetup-v5.0.31_x64.exe \
      c249d91c9693af7ec7b244d8ed0f79eef321e35683361f50e710a58bfced26fa \
 && tar -xzf source.tar.gz --strip-components=1 && patch -p1 < ../innoextract.patch \
 && cmake -B build -DCMAKE_BUILD_TYPE=Release && make -C build -j2 innoextract \
 && build/innoextract --silent --output-dir out setup.exe && mv out/app /opt/stremio \
 && cd / && rm -r /tmp/work && apt-get purge -y --auto-remove $tools && rm -rf /var/lib/apt/lists/*

# This version and no other, instead of the installer that fetches the newest one.
RUN apt-get update && apt-get install -y --no-install-recommends cabextract \
 && cd /tmp && curl -fsSL -o webview2.cab https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/bedba21e-005c-4139-81c2-3d01146d4940/Microsoft.WebView2.FixedVersionRuntime.159.0.4402.78.x64.cab \
 && echo 'd54077f554cd2c9091184320396a4264dc21507c21c5985b487287ab9840682a  webview2.cab' | sha256sum --check \
 && cabextract -q -d webview2 webview2.cab && mv webview2/* /opt/webview2 \
 && rm -r webview2 webview2.cab && apt-get purge -y --auto-remove cabextract && rm -rf /var/lib/apt/lists/*

# Without fonts-wine and fonts-liberation the browser looks for Tahoma until it crashes.
RUN apt-get update \
 && apt-get install -y --no-install-recommends fonts-liberation fonts-wine imagemagick nodejs procps xauth xvfb \
      libasound2t64 libegl1 libfontconfig1 libfreetype6 libgl1 libgl1-mesa-dri libglib2.0-0t64 libgnutls30t64 libpulse0 libudev1 libunwind8 \
      libusb-1.0-0 libwayland-client0 libwayland-egl1 libx11-6 libxcomposite1 libxcursor1 libxext6 libxfixes3 libxi6 libxinerama1 libxkbcommon0 \
      libxkbregistry0 libxrandr2 libxrender1 \
 && rm -rf /var/lib/apt/lists/*

# Debian's Wine 10 lacks IsWindowArranged, and WebView2 crashes without it. Only the 64-bit half, unpacked: the package wants the other one too.
RUN cd /tmp && for part in \
      'wine-stable b44710c2a6ff960e218a7fac7503860e04db0ef838996ea856336efb505f9898' \
      'wine-stable-amd64 5e12c8ed66d3e070fdfe20cd671e8fee7dbb16c40803d607052350c78b9ab589'; do \
      set -- $part \
      && curl -fsSL -o wine.deb "https://dl.winehq.org/wine-builds/debian/pool/main/w/wine/${1}_11.0.0.0~trixie-1_amd64.deb" \
      && echo "$2  wine.deb" | sha256sum --check && dpkg-deb -x wine.deb / && rm wine.deb || exit 1; \
    done; rm /opt/wine-stable/lib/wine/*/*.a

# A mouse and a keyboard, for ../proof.sh.
RUN apt-get update && apt-get install -y --no-install-recommends xdotool && rm -rf /var/lib/apt/lists/*

ARG USER_ID GROUP_ID
# The app keeps its browser's profile next to itself.
RUN groupadd --gid "$GROUP_ID" dev && useradd --uid "$USER_ID" --gid "$GROUP_ID" --create-home --no-log-init dev && chown dev /opt/stremio
USER dev
# WINEDLLOVERRIDES: no .NET and no Internet Explorer, which Wine would offer to download.
ENV PATH=/opt/wine-stable/bin:$PATH LANG=C.UTF-8 WINEDEBUG=-all WINEDLLOVERRIDES=mscoree,mshtml= XDG_RUNTIME_DIR=/tmp
# Where its installer puts it.
RUN wine wineboot --init && wineserver --wait \
 && programs=~/.wine/drive_c/users/dev/AppData/Local/Programs && mkdir -p "$programs" && ln -s /opt/stremio "$programs/Stremio"
