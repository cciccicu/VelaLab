#!/usr/bin/env bash
# Run from the repository root. Only the output directory is printed.
set -eu
out=$(mktemp -d)
covers=examples/watchface/sky/images/Dawn
for src in compilers/watchface/fixtures/*.xml; do
    name=${src##*/}
    dir="$out/${name%.xml}"
    mkdir -p "$dir/images"
    cp "$src" "$dir/watchface.xml"
    cp "$covers"/*[0-9].jpg "$dir/images/"
done
cp examples/watchface/skies/images/{moon,sun}.png "$out/weather/images/"
cp examples/watchface/orbit/images/{n[0-9],timer0,timer3}.png "$out/solo/images/"
cp examples/watchface/orbit/images/{n[0-9],timer[0-3]}.png "$out/clips/images/"
cp examples/watchface/orbit/images/n[012].png "$out/phases/images/"
cp examples/watchface/duo/images/{date,power,timer,steps}{,-item}.png examples/watchface/duo/images/focus.png "$out/twins/images/"
for name in charge seconds zone recovery phases; do
    mkdir -p "$out/$name/fonts"
    cp examples/watchface/mint/fonts/{Dial.ttf,LICENSE.txt} "$out/$name/fonts/"
done
mkdir -p "$out/fprj/images"
cp compilers/watchface/fixtures/row.fprj.in "$out/fprj/row.fprj"
cp "$covers/212x520.jpg" "$out/fprj/images/"
printf '%s\n' "$out"
