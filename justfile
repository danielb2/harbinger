set shell := ["fish", "-c"]

# list justfile tasks
list:
    @just -l

# starts dev server
dev bind="0.0.0.0:32400":
    @mkdir -p config
    @touch config/config.toml
    @cargo watch --version >/dev/null 2>&1 || cargo install cargo-watch
    cargo watch --watch src --watch Cargo.toml --watch Cargo.lock --watch config/config.toml --watch web -x "run -- --bind '{{ bind }}'" | tee output.log | hl -P -L

# runs the tests
test:
    cargo test

commit:
    opencode run  -m 'opencode/beam-free#low' "/commit"

release TYPE="minor":
    opencode run  -m 'opencode/beam-free#low' "do a {{ TYPE }} version bump in cargo.toml. tag the repo with vX.X.X format"
    # git push --tags
    # just publish

# build docker image
image:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! docker buildx version >/dev/null 2>&1; then
        printf 'Docker Buildx is required. Install it with: brew install docker-buildx\n' >&2
        exit 1
    fi
    build_date="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    git_commit="$(git rev-parse --short=7 HEAD)"
    docker buildx build --load --build-arg "GIT_COMMIT=$git_commit" --build-arg "IMAGE_BUILD_DATE=$build_date" -t harbinger:latest .

# build and publish docker image
publish tag="latest":
    #!/usr/bin/env bash
    set -euo pipefail
    if ! docker buildx version >/dev/null 2>&1; then
        printf 'Docker Buildx is required. Install it with: brew install docker-buildx\n' >&2
        exit 1
    fi
    owner="$(gh repo view --json owner --jq .owner.login)"
    username="$(gh api user --jq .login)"
    image="ghcr.io/${owner}/harbinger:{{ tag }}"
    amd64_image="${image}-amd64"
    arm64_image="${image}-arm64"
    gh auth token | docker login ghcr.io --username "$username" --password-stdin
    build_date="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    git_commit="$(git rev-parse --short=7 HEAD)"
    docker buildx build --platform linux/amd64 --push --build-arg "GIT_COMMIT=$git_commit" --build-arg "IMAGE_BUILD_DATE=$build_date" -t "$amd64_image" .
    docker buildx build --platform linux/arm64 --push --build-arg "GIT_COMMIT=$git_commit" --build-arg "IMAGE_BUILD_DATE=$build_date" -t "$arm64_image" .
    docker buildx imagetools create --tag "$image" "$amd64_image" "$arm64_image"

# build and publish the non-stable nightly docker image
nightly: (publish "nightly")

# restart local server
restart:
    kill -HUP (pgrep -x harbinger)

install:
    brew install hl
