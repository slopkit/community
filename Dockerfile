# The image only packages what the CI `build` job compiled: the static musl
# binary and its Topcoat asset bundle (dist/community, dist/assets). Build them
# locally with `scripts/ci.sh dist` before `docker build .`.
FROM docker.io/library/debian:trixie-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
# AssetBundle::load() looks for `assets/` next to the executable.
COPY dist/community /app/community
COPY dist/assets /app/assets
ENV HOST=0.0.0.0 PORT=8080 RUST_LOG=info,sqlx=warn
EXPOSE 8080
USER 65534:65534
CMD ["/app/community"]
