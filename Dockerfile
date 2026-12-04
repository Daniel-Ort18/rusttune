FROM rust:1-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    libasound2-dev \
    libgl1-mesa-dev \
    libwayland-dev \
    libx11-dev \
    libx11-xcb-dev \
    libxcb-randr0-dev \
    libxcb-xinerama0-dev \
    libxcb-xfixes0-dev \
    libxcb-shape0-dev \
    libxcb-render0-dev \
    libxcursor-dev \
    libxi-dev \
    libxrandr-dev \
    libxinerama-dev \
    libxkbcommon-dev \
    libxkbcommon-x11-dev \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY . .
RUN cargo build --release --bin rusttune

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libasound2 \
    libgl1 \
    libwayland-client0 \
    libx11-6 \
    libx11-xcb1 \
    libxcb-randr0 \
    libxcb-xinerama0 \
    libxcb-xfixes0 \
    libxcb-shape0 \
    libxcb-render0 \
    libxcursor1 \
    libxi6 \
    libxrandr2 \
    libxinerama1 \
    libxkbcommon0 \
    libxkbcommon-x11-0 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/rusttune /usr/local/bin/rusttune
EXPOSE 3000
CMD ["rusttune", "--websocket-server"]
