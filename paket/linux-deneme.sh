#!/bin/bash
# Paketi sanal ekranda dener ve görüntüleri deneme/ klasörüne koyar.
# Gerekenler: xvfb openbox xcompmgr xdotool imagemagick x11-utils
set -eu
mkdir -p deneme
export DISPLAY=:77 FATIHX_DATA=$PWD/deneme/veri
unset WAYLAND_DISPLAY XDG_SESSION_TYPE || true
Xvfb :77 -screen 0 1280x800x24 +extension XInputExtension >/dev/null 2>&1 &
sleep 1
setxkbmap tr || true
openbox >/dev/null 2>&1 &
fatihx & uygulama=$!
trap 'kill $(jobs -p) 2>/dev/null || true' EXIT
sleep 3
cek() { import -window root "deneme/$1.png"; }
renk() { convert "deneme/$1.png" -format "%[hex:p{$2,$3}]" info: | cut -c1-6; }
bekle() { test "$(renk "$1" "$2" "$3")" = "$4" || { echo "HATA $1 ($2,$3): $(renk "$1" "$2" "$3"), beklenen $4"; hata=1; }; }
tikla() { xdotool mousemove "$1" "$2"; sleep 0.1; xdotool click 1; sleep 0.4; }
surukle() { xdotool mousemove "$1" "$2" mousedown 1; for i in 1 2 3 4 5 6 7 8; do xdotool mousemove $(($1 + ($3 - $1) * i / 8)) $(($2 + ($4 - $2) * i / 8)); sleep 0.02; done; xdotool mouseup 1; sleep 0.4; }
# Panelin sol üst köşesi: genişliği 260 olan tek pencere.
panel() { xwininfo -root -children | sed -nE 's/.* 260x[0-9]+\+[-0-9]+\+[-0-9]+ +\+([0-9]+)\+([0-9]+).*/\1 \2/p' | head -1; }
panelde() { read -r px py < <(panel); tikla $((px + $1)) $((py + $2)); }
hata=0
# xcompmgr boş masaüstünü gri gösterir.
cek 1-acilis
bekle 1-acilis 300 300 808080
# Araç çubuğu: 800 satırlık ekranda %80 ölçekle 1216,134 konumunda, 48x532.
tikla 1240 207
surukle 200 200 600 200
cek 2-kalem
bekle 2-kalem 400 200 FF3B4E
xdotool key t; sleep 0.3
tikla 200 320
xdotool type --delay 60 "Pardus: ğüşiöç ÜĞİÖÇŞÜ"; sleep 0.4
xdotool key Escape; sleep 0.4
cek 3-yazi
xdotool key e; sleep 0.3
surukle 400 150 400 250
cek 4-silgi
bekle 4-silgi 400 200 808080
# Fare modu: tıklama alttaki pencereye gitmeli.
xdotool key ctrl+F9; sleep 0.4
xterm -u8 -geometry 60x10+100+500 & sleep 2
tikla 200 600
xdotool type --delay 40 "echo alttaki pencere ÜĞİÖÇŞÜ"; sleep 0.5
cek 5-fare-modu
altta=$(xdotool getmouselocation --shell | sed -n 's/WINDOW=//p')
! xprop -id "$altta" WM_CLASS | grep -qi fatihx || { echo "HATA: tıklama alttaki pencereye geçmiyor"; hata=1; }
xdotool key ctrl+F10; sleep 0.4
cek 6-temiz
bekle 6-temiz 250 200 808080
# Tahta paneli, kareli zemin ve sticker.
tikla 1240 537
cek 7-tahta-paneli
xdotool key ctrl+F9; sleep 0.3
tikla 1240 383
sleep 5
cek 8-gif-paneli
panelde 92 21
cek 8-sticker-paneli
panelde 39 113
sleep 1
cek 9-sticker
xdotool key ctrl+F11; sleep 1.5
cek 10-ekran-resmi
ls "$(xdg-user-dir PICTURES 2>/dev/null || echo "$HOME/Resimler")/FatihX" || { echo "HATA: ekran resmi yok"; hata=1; }
# Çubuk gizlenince görev çubuğuna simge durumunda bir pencere gelmeli; o açılınca çubuk dönmeli.
tikla 1240 608
cek 11-ayarlar
panelde 129 296
sleep 1
cek 12-gizli
bekle 12-gizli 1222 300 "$(renk 12-gizli 1100 60)"
gorev=$(for w in $(xprop -root _NET_CLIENT_LIST | grep -oE '0x[0-9a-f]+'); do xprop -id "$w" WM_CLASS | grep -qi fatihx && echo "$w"; done | head -1)
if [ -n "$gorev" ] && xprop -id "$gorev" WM_STATE | grep -q Iconic; then
  xdotool windowactivate "$gorev"; sleep 1
  cek 13-geri-geldi
  test "$(renk 13-geri-geldi 1222 300)" != "$(renk 12-gizli 1222 300)" || { echo "HATA: çubuk geri gelmedi"; hata=1; }
else echo "HATA: görev çubuğunda simge yok ($gorev)"; hata=1; fi
grep VmRSS /proc/$uygulama/status
fatihx
kill -0 $uygulama
exit $hata
