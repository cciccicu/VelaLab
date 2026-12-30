#!/usr/bin/env bash
# Run from the repository root. Only the output directory is printed.
set -eu
out=$(mktemp -d)
covers=examples/watchface/sky/images/Dawn
for src in compilers/watchface/fixtures/*.xml; do
    name=${src##*/}
    dir="$out/${name%.xml}"
    mkdir -p "$dir/images"
    cp "$src" "$dir/main.vwf"
    cp "$covers"/*[0-9].jpg "$dir/images/"
done
cp examples/watchface/skies/images/{moon,sun}.png "$out/weather/images/"
cp examples/watchface/orbit/images/{n[0-9],timer0,timer3}.png "$out/solo/images/"
cp examples/watchface/orbit/images/{n[0-9],timer[0-3]}.png "$out/clips/images/"
cp examples/watchface/orbit/images/n[012].png "$out/phases/images/"
cp examples/watchface/duo/images/{date,power,timer,steps}{,-item}.png examples/watchface/duo/images/focus.png "$out/twins/images/"
mkdir -p "$out/meridian/art"
cp compilers/watchface/fixtures/meridian/orbit.svg "$out/meridian/art/"
cp examples/watchface/sky/images/Dusk/466x466-bg.jpg "$out/meridian/art/dusk.jpg"
for name in charge seconds zone recovery phases meridian; do
    mkdir -p "$out/$name/fonts"
    cp examples/watchface/mint/fonts/{Dial.ttf,LICENSE.txt} "$out/$name/fonts/"
done
guide=compilers/watchface/fixtures/portal
mkdir -p "$out/portal/lua"
for name in Portal GuideOnly; do
    cp "$guide/$name.vwf.in" "$out/portal/$name.vwf"
done
cp "$guide/lua/guide.lua" "$out/portal/lua/"
mkdir -p "$out/fprj/images"
cp compilers/watchface/fixtures/row.fprj.in "$out/fprj/row.fprj"
cp "$covers/212x520.jpg" "$out/fprj/images/"
printf '%s\n' "$out"
