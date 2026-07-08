FROM mcr.microsoft.com/devcontainers/base:ubuntu-22.04

RUN apt-get update && apt-get install -y --no-install-recommends git curl \
    && apt-get clean && rm -rf /var/lib/apt/lists/*

USER vscode
ENV PATH="/home/vscode/.foundry/bin:${PATH}"

RUN curl -L https://foundry.paradigm.xyz | bash \
    && foundryup

USER root
WORKDIR /workspace
