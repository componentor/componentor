# The componentor.com control plane as one small container image. Build it from the repository root:
#
#   docker build -f crates/control-plane/Dockerfile -t componentor-control-plane .
#
# It follows the server's Dockerfile in the repository root. It's a separate file, so that building
# the server never compiles the control plane: self-hosters don't need it.

# The images are named by digest too, so that the same commit is always built from the same parts. They get no fixes by
# themselves. To renew them, before each release at the latest, ask for the digest of each name, and put in what it says
# after "Digest". It must be the one for all processors, which lists linux/amd64 and linux/arm64:
#
#   docker buildx imagetools inspect rust:1.100.1-slim-trixie

FROM rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p componentor-control-plane \
 && install -D target/release/componentor-control-plane /out/componentor-control-plane

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
WORKDIR /app
COPY --from=build /out/componentor-control-plane /app/componentor-control-plane
# Laravel reads and writes storage/ next to the binary. Mount something writable there to keep the
# root filesystem read-only.
#
# Mount a disk that stays at /app/storage/app/deleted-accounts, or wherever DELETED_ACCOUNTS_DIR says. It holds the IDs
# of deleted accounts, which the app deletes again after a backup of the database is restored. Never restore an older
# copy of it together with the database.
COPY --chown=nonroot:nonroot crates/control-plane/storage /app/storage
ENV APP_BASE_PATH=/app \
    APP_ENV=production \
    APP_DEBUG=false \
    APP_CIPHER=aes-256-gcm \
    LOG_CHANNEL=stderr \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000
USER nonroot
EXPOSE 8000
ENTRYPOINT ["/app/componentor-control-plane"]
