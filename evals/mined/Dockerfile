FROM debian:stable-slim
RUN apt-get update -qq \
 && apt-get install -qq -y --no-install-recommends bats bsdextrautils ca-certificates file git jq procps python3 util-linux \
 && rm -rf /var/lib/apt/lists/* && useradd -u 1000 -m bench
USER 1000
