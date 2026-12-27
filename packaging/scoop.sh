#!/usr/bin/env bash
# After sendoff installs the release, use the release host's GitHub login
# to update the separate Scoop bucket. The tag workflow can write only here.
set -euo pipefail

version=$(frictionfit --version | sed -nE 's/^frictionfit ([0-9]+\.[0-9]+\.[0-9]+)$/\1/p')
[ -n "$version" ] || { echo "scoop: expected an installed frictionfit release" >&2; exit 1; }
base=https://github.com/sunfmin/frictionfit/releases/download/v$version
zip=$base/frictionfit-$version-windows-x86_64.zip
manifest=$(curl -fsSL --retry 3 "$base/frictionfit.json")
hash=$(curl -fsSL --retry 3 "$zip" | shasum -a 256 | cut -d' ' -f1)
jq -e --arg v "$version" --arg url "$zip" --arg hash "$hash" '
    (keys - ["version", "description", "homepage", "license", "architecture", "bin"]) == [] and
    .version == $v and .bin == "frictionfit.exe" and
    .architecture == {"64bit": {url: $url, hash: $hash}}
' <<<"$manifest" >/dev/null || { echo "scoop: manifest and Windows ZIP disagree" >&2; exit 1; }

file=repos/sunfmin/scoop-bucket/contents/bucket/frictionfit.json
entry=$(gh api "$file")
old=$(jq -er '.content | gsub("\\s"; "") | @base64d | fromjson | .version' <<<"$entry")
[ "$old" != "$version" ] || exit 0
if [ "$(printf '%s\n' "$old" "$version" | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)" != "$version" ]; then
    echo "scoop: the bucket already has a newer version ($old)" >&2
    exit 1
fi
sha=$(jq -er .sha <<<"$entry")
content=$(base64 <<<"$manifest")
gh api --method PUT "$file" --silent -f "message=frictionfit $version" -f "sha=$sha" -f "content=$content"
