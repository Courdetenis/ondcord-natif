# À construire depuis la racine du dépôt :
#   docker build -f deploiement/Dockerfile -t ondcord-serveur:essai .
FROM rust:1.100.0-alpine AS construction
# Sans cela, rustup suivrait rust-toolchain.toml et téléchargerait la cible Windows.
ENV RUSTUP_TOOLCHAIN=1.100.0
# Le processeur du NAS (i5-3470) n'a pas AVX2.
ENV RUSTFLAGS="-C target-cpu=x86-64-v2"
ARG CARGO_BUILD_JOBS=5
ENV CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS
# libopus, pour la soundboard, se compile avec cmake.
RUN apk add --no-cache cmake make
WORKDIR /depot
COPY . .
RUN --mount=type=cache,id=ondcord-serveur-cargo,target=/usr/local/cargo/registry \
    --mount=type=cache,id=ondcord-serveur-target,target=/depot/target \
    cargo build --release --locked -p ondcord-serveur \
    && cp target/release/ondcord-serveur /ondcord-serveur

# Binaire statique : l'image finale ne contient que lui.
FROM scratch
COPY --from=construction /ondcord-serveur /ondcord-serveur
USER 10001:10001
ENTRYPOINT ["/ondcord-serveur"]
