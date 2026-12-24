# Build against glibc 2.35. Use this image on each
# native architecture. The compiler, dependencies and source arrive separately.
ARG UBUNTU=docker.io/library/ubuntu:22.04
FROM ${UBUNTU}
ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update -q && apt-get install -y --no-install-recommends \
    ca-certificates curl git make patch pkg-config unzip bzip2 file \
    build-essential bison flex perl python3 \
    libwayland-dev libwayland-bin wayland-protocols libxkbcommon-dev \
    libxcb1-dev libxcb-randr0-dev libfontconfig1-dev libfreetype-dev libharfbuzz-dev \
    libatk-bridge2.0-dev libatk1.0-dev libglib2.0-dev desktop-file-utils \
    && curl -fsSL --retry 3 https://apt.llvm.org/llvm-snapshot.gpg.key -o /usr/share/keyrings/llvm.asc \
    && echo "8b2a587ffd672c4687e7581dad4b2f6c1bb2ad6b480cd9771ba2ff48e0b8c75d  /usr/share/keyrings/llvm.asc" | sha256sum -c - \
    && echo "deb [signed-by=/usr/share/keyrings/llvm.asc] https://apt.llvm.org/jammy/ llvm-toolchain-jammy-23 main" > /etc/apt/sources.list.d/llvm.list \
    && apt-get -o Acquire::Retries=3 -o APT::Update::Error-Mode=any update -q \
    && apt-get install -y --no-install-recommends clang-23 lld-23 llvm-23 \
    && rm -rf /var/lib/apt/lists/*
ENV PATH=/opt/blood:/usr/lib/llvm-23/bin:$PATH BLOOD_NO_RELR=1
WORKDIR /work
