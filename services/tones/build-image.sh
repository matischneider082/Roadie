#!/usr/bin/env bash
# Prepare one Linux/amd64 Docker archive. No daemon or root access is needed to build.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $(uname -sm) == "Linux x86_64" ]] || { echo 'Build on Linux x86_64.' >&2; exit 1; }
revision=$(git rev-parse HEAD)
version=${revision:0:12}
output=${1:-"$PWD/target/roadie-$version.tar"}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root=$stage/root
install -d "$root/opt/roadie" "$root/usr/local/bin" "$root/run/roadie" "$root/run/secrets" "$root/data"
base=python:3.13-slim-trixie@sha256:8ecf205d1da0963036b80808e1d91b2a92c6eb305ecf9e663b5b4934e33d0f1f

# The prebuilt mode packages the output of the same steps from a CI build.
if [[ ${ROADIE_PREBUILT:-0} != 1 ]]; then
  cargo build --locked --release -p rh-ai --bin roadie-tones -p roadie --bin roadie-mcp
  (cd apps/web && npm ci && npm run build)
fi
if ! (cd assets/instruments && sha256sum --check --quiet SHA256SUMS) 2>/dev/null; then
  GITHUB_REPOSITORY=${GITHUB_REPOSITORY:-matischneider082/Roadie} .github/scripts/fetch-instruments.sh assets/instruments needed
fi
(cd assets/instruments && sha256sum --check --quiet SHA256SUMS)
install -d "$root/opt/roadie/instruments"
while read -r sum file; do
  [[ $sum == '#' ]] || install -m 0644 "assets/instruments/$file" "$root/opt/roadie/instruments/"
done < assets/instruments/SHA256SUMS
install -m 0644 assets/instruments/{CREDITS.md,SHA256SUMS} "$root/opt/roadie/instruments/"
install -m 0644 services/tones/{server.py,live.py,catalog.py,projects.py,storage.py,tabs.py,worker.py,workflows.md,references.json} LICENSE THIRD_PARTY.md "$root/opt/roadie/"
cp -R apps/web/dist "$root/opt/roadie/web"
for bin in roadie-tones roadie-mcp; do
  strip -o "$root/usr/local/bin/$bin" "target/release/$bin"
done
uv export --project services/tones --frozen --no-dev --no-emit-project -o "$stage/requirements.txt" >/dev/null
uv pip install --python 3.13 --require-hashes --no-deps --no-compile-bytecode \
    --target "$root/opt/roadie/packages" -r "$stage/requirements.txt"
rm -rf "$root/opt/roadie/packages/bin"
# Include only the files staged above. The build tree and runtime credentials never enter an image layer.
tar --sort=name --owner=0 --group=0 --mtime="@$(git show -s --format=%ct HEAD)" -C "$root" -cf "$stage/roadie.tar" opt usr run data
crane mutate "$base" --platform linux/amd64 --append "$stage/roadie.tar" \
  --user 1000:1000 --workdir /opt/roadie --entrypoint /usr/local/bin/python --cmd /opt/roadie/server.py \
  --env "ROADIE_REVISION=$revision" --env "ROADIE_HOST=0.0.0.0" --env "ROADIE_DATA=/data" --env "ROADIE_TOKEN_FILE=/run/secrets/roadie" \
  --env "ROADIE_WEB=/opt/roadie/web" --env "ROADIE_INSTRUMENTS=/opt/roadie/instruments" \
  --env "PYTHONPATH=/opt/roadie/packages" --env "PYTHONDONTWRITEBYTECODE=1" --env "HOME=/tmp" \
  --env "XDG_RUNTIME_DIR=/run" --exposed-ports 8765/tcp \
  --label "org.opencontainers.image.revision=$revision" \
  --label "org.opencontainers.image.source=https://github.com/matischneider082/Roadie" \
  -t "roadie:$version" --output "$output"
echo "Load $output as roadie:$version"
