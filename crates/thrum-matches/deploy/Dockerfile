FROM gcr.io/distroless/cc-debian12:nonroot
WORKDIR /match
COPY thrum-matches ./thrum-matches
COPY host/ ./host/
USER 65532:65532
STOPSIGNAL SIGTERM
ENTRYPOINT ["/match/thrum-matches"]
