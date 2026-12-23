#!/bin/sh
# 下载 Sparkle 到 target/，核对校验和，打印它所在的目录。已经有了就直接用。
#
# 换版本时三处一起改：版本号、校验和、docs/plan.md 第二节里核实过的事实。
set -eu
cd "$(dirname "$0")/.."

version=2.11.1
sha256=d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98
dir=target/sparkle-$version

if [ ! -d "$dir" ]; then
    mkdir -p target
    work=$(mktemp -d target/sparkle.XXXXXX)
    trap 'rm -rf "$work"' EXIT
    curl --fail --silent --show-error --location --retry 3 --output "$work/sparkle.tar.xz" \
        "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
    echo "$sha256  $work/sparkle.tar.xz" | shasum -a 256 --check --quiet >&2
    mkdir "$work/sparkle"
    tar -xf "$work/sparkle.tar.xz" -C "$work/sparkle"
    # 全部弄好了才改名，中途失败不会留下半个目录。
    mv "$work/sparkle" "$dir"
fi
echo "$dir"
