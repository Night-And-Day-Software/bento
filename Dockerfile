FROM rust:1-trixie

RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        bubblewrap build-essential ca-certificates curl gdb git llvm-19-dev \
        patchelf python3 shellcheck valgrind \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add rustfmt clippy

ENV PATH="/usr/lib/llvm-19/bin:${PATH}" PARCEL_CC=/usr/bin/cc
WORKDIR /workspace
CMD ["bash"]
