# Only packs the static binaries that the CI has built and tested:
#   docker buildx build --platform linux/amd64,linux/arm64 .
# expects them in image/amd64/groovelint and image/arm64/groovelint
FROM scratch
ARG TARGETARCH
COPY image/${TARGETARCH}/groovelint /groovelint
COPY LICENSE /LICENSE
ENV GROOVELINT_DB=/config/groovelint.db \
    GROOVELINT_LISTEN=0.0.0.0:3230
USER 1000:1000
EXPOSE 3230
HEALTHCHECK --interval=60s --timeout=5s --start-period=10s CMD ["/groovelint", "health"]
ENTRYPOINT ["/groovelint"]
CMD ["serve", "/music"]
