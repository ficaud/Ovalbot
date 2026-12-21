.PHONY: dev up shell rebuild dev-update

dev: up

dev shell:
	devcontainer exec --workspace-folder . zsh

up:
	./scripts/devbox-up.sh

rebuild dev-update:
	./scripts/devbox-up.sh --pull-base --remove-existing-container --build-no-cache
