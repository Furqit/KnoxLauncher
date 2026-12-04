FROM docker.io/library/rust:bookworm

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential clang lld cmake pkg-config \
    libfontconfig-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libwayland-dev libxcb1-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libvulkan-dev libgl1-mesa-dev libegl1-mesa-dev libgles2-mesa-dev \
    && rm -rf /var/lib/apt/lists/*
