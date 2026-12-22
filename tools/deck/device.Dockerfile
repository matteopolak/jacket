# Stands in for the Steam Deck's screen and sound: gamescope with its own Xwayland at 1280x800 and a
# PulseAudio null sink. Games do not run here but in runtime.Dockerfile, which shares this
# container's display. See tools/deck/run.py.
FROM public.ecr.aws/docker/library/debian:trixie@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c AS base
RUN printf 'deb http://deb.debian.org/debian trixie-backports main contrib\n' > /etc/apt/sources.list.d/backports.list \
 && apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      gamescope/trixie-backports xwayland mesa-vulkan-drivers/trixie-backports libgl1-mesa-dri/trixie-backports \
      mesa-libgallium/trixie-backports libglx-mesa0/trixie-backports libegl-mesa0/trixie-backports libgbm1/trixie-backports \
      x11-utils xdotool libxtst6 imagemagick python3 pulseaudio pulseaudio-utils \
 && rm -rf /var/lib/apt/lists/*

# Debian's gamescope needs a DRM device, which a software Vulkan driver does not have, so it is
# built again from Debian's source with that requirement removed.
FROM base AS gamescope
RUN printf 'deb-src http://deb.debian.org/debian trixie-backports main contrib\n' >> /etc/apt/sources.list.d/backports.list \
 && apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y dpkg-dev build-essential \
 && DEBIAN_FRONTEND=noninteractive apt-get build-dep -y -t trixie-backports gamescope \
 && mkdir /src && cd /src && apt-get source gamescope/trixie-backports
COPY patch_gamescope.py /src/
RUN cd /src/gamescope-*/ && python3 /src/patch_gamescope.py src/rendervulkan.cpp \
 && meson setup build --buildtype=release -Denable_openvr_support=false -Dpipewire=disabled \
 && ninja -C build \
 && mkdir /out && cp build/src/gamescope build/src/gamescopereaper build/src/gamescopectl /out/

FROM base
COPY --from=gamescope /out/ /usr/local/bin/
