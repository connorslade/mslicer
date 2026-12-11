#!/bin/bash

root=$(dirname "${BASH_SOURCE[0]}")
out="$root/package"
target="$root/../../target/release"

# todo: package with install script like build-install.sh
mkdir -p $out
cp $target/mslicer $out
cp $target/slicer $out
