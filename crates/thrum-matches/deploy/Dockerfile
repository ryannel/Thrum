FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
WORKDIR /match
COPY thrum-matches ./thrum-matches
COPY --chown=65532:65532 host/ ./host/
USER 65532:65532
STOPSIGNAL SIGTERM
ENTRYPOINT ["/match/thrum-matches"]
