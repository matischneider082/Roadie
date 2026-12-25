#!/usr/bin/env bash
# Fetches the recorded instruments into a folder. They are too large for the repository, so they are files of
# a release of their own. assets/instruments/SHA256SUMS, which is in the repository, says which packs belong
# to this version of the code and what is in them; its first line names the release:
#
#   # release: instruments-1
#   0f1e...  stage-piano.rhpack
#
# scripts/instrument-sums.mjs writes it. Without that file there are no packs yet, and the apps play their modelled
# voices instead. That is only a warning, unless the second word is "needed", as it is for a release.
# Works on Linux, macOS and Windows. Needs GH_TOKEN and GITHUB_REPOSITORY.
set -euo pipefail

folder=${1:?which folder?}
list=$folder/SHA256SUMS

if [[ ! -f $list && ${2:-} == needed ]]; then
  echo "::error::$list does not exist. Release the instrument packs first, or people get an app without recordings."
  exit 1
elif [[ ! -f $list ]]; then
  echo "::warning::$list does not exist, so this is built without recorded instruments."
  exit 0
fi

# Fetched somewhere else first, so that a pack with the wrong contents never gets into the folder.
fresh=$(mktemp -d)
trap 'rm -rf "$fresh"' EXIT
tr -d '\r' < "$list" > "$fresh/whole"

release=$(head -n 1 "$fresh/whole" | sed -nE 's/^# release: ([A-Za-z0-9][A-Za-z0-9._-]{0,63})$/\1/p')
if [[ -z $release ]]; then
  echo "::error::The first line of $list has to be '# release: <tag>'."
  exit 1
fi
grep -vE '^(#.*)?$' "$fresh/whole" > "$fresh/list" || true
# Plain names only: nothing in the list may lead out of the folder.
if [[ ! -s $fresh/list ]] || grep -vE '^[0-9a-f]{64} [ *][a-z0-9][a-z0-9-]{0,63}\.rhpack$' "$fresh/list"; then
  echo "::error::Apart from comments, $list may only have checksums and names of packs."
  exit 1
fi

# Whoever passes the recordings on has to name the people who made them.
if [[ ! -f $folder/CREDITS.md ]]; then
  echo "::error::$folder/CREDITS.md is missing. The recordings may only be passed on together with it."
  exit 1
fi

# Between the first upload of the code and the first release of the packs there is a list, but nothing to fetch.
if [[ ${2:-} != needed ]] && ! gh release view "$release" --repo "$GITHUB_REPOSITORY" > /dev/null 2>&1; then
  echo "::warning::The release $release does not exist yet, so this is built without recorded instruments."
  exit 0
fi
gh release download "$release" --repo "$GITHUB_REPOSITORY" --pattern '*.rhpack' --dir "$fresh"
if command -v sha256sum > /dev/null; then
  (cd "$fresh" && sha256sum -c list)
else
  (cd "$fresh" && shasum -a 256 -c list)
fi
while read -r _ name; do
  mv "$fresh/${name#\*}" "$folder/"
done < "$fresh/list"
echo "The instruments of $release are in $folder."
