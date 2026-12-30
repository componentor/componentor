# The Componentor server as one small container image.
#
# Build stage: the pinned toolchain from rust-toolchain.toml compiles a release binary, on a system that is old enough
# for the program to run on nearly every Linux. The same program is what people download (release/build.sh).
# Runtime stage: distroless (glibc, no shell, no package manager), running as a non-root user.
# Kubernetes checks health over HTTP at /up, so the image needs no curl or shell of its own.

# The images are named by digest too, so that the same commit is always built from the same parts. They get no fixes by
# themselves. To renew them, before each release at the latest, ask for the digest of each name, and put in what it says
# after "Digest". It must be the one for all processors, which lists linux/amd64 and linux/arm64:
#
#   docker buildx imagetools inspect almalinux:8

FROM rust:1.100.1-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS rust

# glibc 2.28, from 2018. It gets fixes until 2029.
FROM almalinux:8@sha256:768bedc30fe0a536adb0a65d2eddb7caad364e514fbddd0ae9e026975f590342 AS build
RUN dnf -y install gcc gcc-c++ make && dnf clean all
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
WORKDIR /src
COPY . .
# The toolchain that is there, without the parts of rust-toolchain.toml that only developers need.
# The core is built for browsers too, and is inside the program with our own plugins.
RUN export RUSTUP_TOOLCHAIN="$(ls /usr/local/rustup/toolchains)" \
 && rustup target add wasm32-unknown-unknown \
 && cargo build --release --locked -p componentor-server \
 && install -D target/release/componentor-server /out/componentor-server \
 && /usr/libexec/platform-python -I release/notices.py /out/licenses "$(uname -m)-unknown-linux-gnu"

# Only the program and its licenses, for release/build.sh. A plain `docker build` leaves this out of the image.
FROM scratch AS program
COPY --from=build /out /

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
WORKDIR /app
# With the licenses of everything in it, which they ask for.
COPY --from=build /out /app
# Everything that must last is in storage/: give it a volume. Without DATABASE_URL, that is the whole site, with its key.
# With another database, it's the uploaded pictures, unless FILESYSTEM_DISK is s3. The rest can be read-only.
#
# There's no VOLUME line here on purpose. Docker would then make a volume without a name for each container, which looks
# like it lasts and is left behind by the next one. Instead, the site says when there's no volume.
COPY --chown=nonroot:nonroot crates/server/storage /app/storage
# SQLite needs a place for its own temporary files, and in a read-only container there is no other.
ENV COMPONENTOR_IN_CONTAINER=true \
    APP_BASE_PATH=/app \
    SQLITE_TMPDIR=/app/storage \
    APP_ENV=production \
    APP_DEBUG=false \
    APP_CIPHER=aes-256-gcm \
    LOG_CHANNEL=stderr \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000
USER nonroot
EXPOSE 8000
ENTRYPOINT ["/app/componentor-server"]
