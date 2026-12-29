#!/usr/bin/env bash
# scripts/devbox-up.sh — start the dev container with the optional SDK image.
#
# The devcontainers CLI does not read .env files for Dockerfile-based dev
# containers: it substitutes ${localEnv:VAR} from the shell environment. This
# wrapper sources .env.devbox (gitignored) when present and exports
# DEVBOX_BASE_IMAGE, so a personal "SDK" image reference (e.g. the Busyport
# image) stays out of the repo. With no .env.devbox, the pinned Ubuntu 24.04
# default from the Dockerfile is used — the same base CI builds on.
#
# Usage: ./scripts/devbox-up.sh [--pull-base] [devcontainer up args]
#   e.g. ./scripts/devbox-up.sh --pull-base --remove-existing-container
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ -f .env.devbox ]]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env.devbox
  set +a
fi

: "${DEVBOX_BASE_IMAGE:=ubuntu:24.04}"
export DEVBOX_BASE_IMAGE

# Busyport's onstart includes the shared gitconfig when this directory exists.
# The CLI's --mount option does not accept readonly; pass it to Docker via runArgs.
unset DEVBOX_GIT_MOUNT
if [[ $DEVBOX_BASE_IMAGE == ghcr.io/busymoood/docker-ide:* ]]; then
  mkdir -p "$HOME/.config/busyport"
  export DEVBOX_GIT_MOUNT="--mount=type=bind,source=$HOME/.config/busyport,target=/home/dev/.config/busyport,readonly"
fi

# Let Docker parse the optional file; never evaluate its contents as shell code.
if [[ -f .ai.env ]]; then
  export DEVBOX_ENV_ARG="--env-file=$PWD/.ai.env"
fi

if [[ ${1:-} == --pull-base ]]; then
  docker pull "$DEVBOX_BASE_IMAGE"
  shift
fi

exec devcontainer up --workspace-folder . "$@"
