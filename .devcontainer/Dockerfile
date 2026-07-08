FROM mcr.microsoft.com/devcontainers/javascript-node:20

RUN apt-get update && apt-get install -y --no-install-recommends git curl \
    && apt-get clean && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
