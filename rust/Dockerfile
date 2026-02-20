FROM rust:1.85-slim

WORKDIR /app

# Install cross-compilation tools for Windows
RUN apt-get update && apt-get install -y \
    gcc-mingw-w64-x86-64 \
    && rm -rf /var/lib/apt/lists/*

# Add Windows target
RUN rustup target add x86_64-pc-windows-gnu

# Copy project files
COPY Cargo.toml Cargo.lock* ./
COPY src/ ./src/
COPY tests/ ./tests/

# Build Linux release
RUN cargo build --release 2>&1

# Build Windows release
RUN cargo build --release --target x86_64-pc-windows-gnu 2>&1

CMD ["cargo", "test"]
