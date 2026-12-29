FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends \
    pipewire pipewire-pulse pipewire-alsa wireplumber dbus pulseaudio-utils alsa-utils \
    sox python3-minimal python3-numpy espeak-ng iproute2 ca-certificates \
    xvfb mesa-vulkan-drivers openbox x11-utils libxkbcommon-x11-0 \
    libxcursor1 libxi6 libxrandr2 libwayland-client0 && rm -rf /var/lib/apt/lists/*
