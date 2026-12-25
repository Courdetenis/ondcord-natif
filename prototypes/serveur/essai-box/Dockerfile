FROM debian:13
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        chromium chromium-driver curl iproute2 iptables openssl procps python3 python3-selenium
COPY --from=livekit/livekit-server:v1.14.1 /livekit-server /usr/local/bin/
COPY --from=ondcord-serveur:proto /ondcord-serveur /usr/local/bin/
ADD --checksum=sha256:d82d9d2075fd0b0dfb28d3f00f2e6149932f2f04289f00c29f0bbb18cc246eac https://cdn.jsdelivr.net/npm/livekit-client@2.26.3/dist/livekit-client.umd.js /essai/
COPY prototypes/serveur/essai-box/ deploiement/livekit.yaml /essai/
CMD ["bash", "/essai/essai.sh"]
