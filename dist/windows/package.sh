#!/bin/bash

root=$(dirname "${BASH_SOURCE[0]}")
out="$root/package"
target="$root/../../target/release"

mkdir -p $out
cp $target/mslicer.exe $out
cp $target/slicer.exe $out
