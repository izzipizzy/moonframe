# Build only the fixture daemon, using the same pinned compiler as the workspace.
FROM rust:1.100.1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /build
COPY Cargo.toml rust-toolchain.toml ./
COPY crates ./crates
COPY apps/moonmail/Cargo.toml apps/moonmail/Cargo.lock ./apps/moonmail/
COPY apps/moonmail/crates ./apps/moonmail/crates
WORKDIR /build/apps/moonmail
RUN cargo build --locked --release -p moonmail-test-maild

FROM debian:bookworm-slim
RUN useradd --uid 10001 --create-home fixture && mkdir /state && chown fixture:fixture /state
COPY --from=build /build/apps/moonmail/target/release/moonmail-test-maild /usr/local/bin/moonmail-test-maild
USER fixture
EXPOSE 1993 1465 1143 1587
ENTRYPOINT ["moonmail-test-maild"]
CMD ["--bind", "0.0.0.0", "--state", "/state"]
