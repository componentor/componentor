# The program that makes hosted sites, as one small container image. Build it from the repository root:
#
#   docker build -f crates/hosting-worker/Dockerfile -t componentor-hosting .
#
# It does nothing until somebody has run it once with the word `begin`, on a new machine with an empty disk.
#
# It follows the control plane's Dockerfile, which says how to renew the images named here. It's only for a cluster: the
# driver for Docker needs the `docker` program, which isn't in it.

FROM rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p componentor-hosting-worker \
 && install -D target/release/componentor-hosting /out/componentor-hosting

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
COPY --from=build /out/componentor-hosting /componentor-hosting
# The disk space with the backups goes here, and is all that it writes to.
ENV HOSTING_WITH=kubernetes HOSTING_FOLDER=/backups
USER nonroot
ENTRYPOINT ["/componentor-hosting"]
