# The trials on Linux. The plugins are built outside and put in as they are, so that every system runs the same files.
FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY . .
ARG FEATURES=""
RUN nice -n 19 cargo build -q -j 3 --locked --release -p trial-host --features "$FEATURES" && cp target/release/trial-host /

# What the CMS itself runs in, with the same user.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /trial-host /trial-host
COPY made /made
ENV MADE=/made
USER nonroot
ENTRYPOINT ["/trial-host"]
