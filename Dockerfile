# Only packs the static binaries that the CI has built and tested:
#   docker buildx build --platform linux/amd64,linux/arm64 .
# expects them in image/amd64/groovelint and image/arm64/groovelint.
# Two images: the small one, and with "--target with-rclone" one for external backups.
FROM scratch AS small
ARG TARGETARCH
COPY image/${TARGETARCH}/groovelint /groovelint
COPY LICENSE /LICENSE
ENV GROOVELINT_DB=/config/groovelint.db \
    GROOVELINT_LISTEN=0.0.0.0:3230 \
    GROOVELINT_BACKUP=/backup
USER 1000:1000
EXPOSE 3230
HEALTHCHECK --interval=60s --timeout=5s --start-period=10s CMD ["/groovelint", "health"]
ENTRYPOINT ["/groovelint"]
CMD ["serve", "/music"]

FROM rclone/rclone:1.75.0 AS rclone

FROM small AS with-rclone
COPY --from=rclone /usr/local/bin/rclone /usr/local/bin/rclone
COPY --from=rclone /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
ENV PATH=/usr/local/bin \
    HOME=/config \
    RCLONE_CONFIG=/config/rclone.conf

# the default is the last one
FROM small
