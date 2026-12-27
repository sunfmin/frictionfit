#!/usr/bin/env bash
# sendoff can resume this step after the checkout or the installed version
# has moved. Use the tag's assets and the release host's GitHub login.
set -euo pipefail

[[ $# == 1 && $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage: release.sh scoop vX.Y.Z" >&2; exit 2; }
version=${1#v}
file=repos/sunfmin/scoop-bucket/contents/bucket/frictionfit.json
sha=$(gh api "$file" --jq '
    def parts: split(".") | map(tonumber);
    def old: .content | @base64d | fromjson | .version | parts;
    def new: "'"$version"'" | parts;
    if old > new then error("scoop: the bucket holds a newer version")
    elif old == new then "current" else .sha end')
[ "$sha" != current ] || exit 0

repo=sunfmin/frictionfit
zip=frictionfit-$version-windows-x86_64.zip
assets=$(gh api "repos/$repo/releases/tags/$1" --jq '
    def asset(name): .assets[] | select(.name == name and .state == "uploaded");
    select(.draft == false) | [asset("frictionfit.json").id, asset("'"$zip"'").digest] | @tsv')
read -r id digest <<<"$assets"
if ! [[ $id =~ ^[0-9]+$ && $digest =~ ^sha256:[0-9a-f]{64}$ ]]; then
    echo "scoop: missing manifest or Windows ZIP digest for $1" >&2
    exit 1
fi
url=https://github.com/$repo/releases/download/$1/$zip
content=$(gh api "repos/$repo/releases/assets/$id" -H 'Accept: application/octet-stream' --jq '
    select((keys - ["version", "description", "homepage", "license", "architecture", "bin"]) == [] and
        .version == "'"$version"'" and .bin == "frictionfit.exe" and
        .architecture == {"64bit": {url: "'"$url"'", hash: "'"${digest#sha256:}"'"}}) | @base64')
[ -n "$content" ] || { echo "scoop: manifest and Windows ZIP disagree for $1" >&2; exit 1; }
gh api --method PUT "$file" --silent -f "message=frictionfit $version" -f "sha=$sha" -f "content=$content"
