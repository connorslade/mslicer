#!/bin/bash

root=$(dirname "${BASH_SOURCE[0]}")
out="$root/package"
target="$root/../../target/release"

mkdir -p $out/mslicer.app/Contents/Resources $out/mslicer.app/Contents/MacOS
cp $root/../icon/icon.icns $out/mslicer.app/Contents/Resources
cp $root/Info.plist $out/mslicer.app/Contents
cp $target/mslicer $out/mslicer.app/Contents/MacOS
cp $target/slicer $out/slicer
