#!/bin/bash
# Linux GIF penceresini sanal ekranda dener; siteler veri merkezlerini engelleyebildiği için yalnızca bilgi verir.
set -u
mkdir -p deneme
export DISPLAY=:78
Xvfb :78 -screen 0 1100x800x24 >/dev/null 2>&1 & ekran=$!
trap 'kill $ekran' EXIT
sleep 1
sonuc=1
i=0
for adres in https://klipy.com/gifs/talking-tom-tiktok-sticker https://giphy.com/gifs/cat-funny-JIX9t2j0ZTN9S https://tenor.com/view/cat-gif-25594567; do
  i=$((i + 1))
  (sleep 35; import -window root "deneme/gif-$i.png") &
  if gif=$(timeout 45 /usr/lib/fatihx/fatihx-gif "$adres" auto "$PWD/deneme/web"); then echo "$adres -> $gif"; sonuc=0; else echo "$adres: yanıt yok ($?)"; fi
  curl -sSL -m 20 -o /dev/null -w "curl: %{http_code}\n" "$adres"
done
exit $sonuc
