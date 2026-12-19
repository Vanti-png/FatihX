# FatihX

Akıllı tahtalar ve bilgisayarlar için modern, özgür bir ekran kalemi. Açık olan her şeyin (PDF, sunum, video, tarayıcı) üstüne çizer; GIF, sticker ve görsel ekler. Windows ve Linux'ta (Pardus) çalışır.

![FatihX ile kareli tahtada çizim, şekiller ve sticker'lar](docs/ekran.png)

## İndir

[Releases](https://github.com/Vanti-png/FatihX/releases/latest) sayfasından bilgisayarına uyanı seç:

| Dosya | Kimin için |
| --- | --- |
| `FatihX-Kurulum` | Windows 10 ve 11 |
| `FatihX-Portable` | Windows 10 ve 11, kurmadan çalıştırmak isteyenler |
| `FatihX-EskiBilgisayar-32bit` | Windows 7 ve 8, 32 bit Windows 10. Tarayıcı penceresi yoktur, GIF araması panelde çalışır |
| `fatihx_..._amd64.deb` | Pardus, Debian, Ubuntu, Linux Mint |
| `fatihx-...-linux-x86_64` | Diğer Linux dağıtımları, tek dosya |

Pardus'ta kurmak için dosyaya çift tıkla ya da:

```sh
sudo apt install ./fatihx_*_amd64.deb
```

Ekran kartı hızlandırması ve tarayıcı motoru gerektirmez; çizimi işlemci yapar. Electron ile yazılmış 1.x sürümü kuruluysa önce onu kaldır. Ayarların ve eklediğin görseller korunur.

## Özellikler

- **Kalemler:** kalem, basınca veya hıza duyarlı fırça, fosforlu, kendiliğinden kaybolan lazer. 24 hazır renk ve özel renk.
- **Sticker ve GIF:** 18 özgün hareketli sticker, 161 emoji, kendi GIF / PNG / JPG / WebP / SVG dosyaların. Dosyadan, panodan, bağlantıdan veya (Windows'ta) sürükleyip bırakarak eklenir; taşınır, büyütülür, döndürülür.
- **GIF arama:** konular ve arama kutusu panelin içindedir; Klipy, Giphy veya Tenor'dan gelen GIF'e tıklayınca ekrana eklenir. Sitenin kendi sayfası da açılabilir (Windows'ta Edge WebView2, Linux'ta `libwebkit2gtk-4.1-0` ile).
- **Şekiller:** 18 şekil; oklar, çokgenler, prizma, silindir, koni, koordinat düzlemi, sayı doğrusu.
- **Geometri aletleri:** cetvel, 45° ve 30-60° gönye, iletki, pergel. Taşınır, döndürülür (iki parmakla da), boyutlandırılır; düz kenarları birbirine değince yapışır; kalem kenarlarını izler, pergel yay ve çember çizer. Ölçeklerde 1 birim, kareli sayfada 1 karedir.
- **Silgi:** sürterek silme veya nesneyi tümüyle silme. 100 adıma kadar geri alma.
- **Tahta:** beyaz, krem, siyah, yeşil, kareli, çizgili, noktalı ve nota zeminleri; çoklu sayfa.
- **Sunum araçları:** spot ışığı, perde, geri sayım sayacı.
- **Kaydetme:** ekran görüntüsü, ekrandan kesme, çok sayfalı PDF, yeniden açılabilen `.fatihx` dosyası.
- **Güncelleme:** Ayarlar panelinde sürüm numarası durur. Yeni sürüm çıkınca yanında yazar; basınca iner, kurulur ve program yeniden açılır.
- Çoklu dokunma, açık ve koyu tema, çözünürlüğe göre seçilen ve %50 ile %300 arasında değiştirilebilen arayüz boyutu.

Çizimlerin ve görsellerin bilgisayarında kalır. Uygulama yalnızca Ayarlar panelini açtığında (yeni sürüm için GitHub’a bakar), GIF sekmesini açtığında, GIF aradığında veya bağlantıdan görsel eklediğinde internete bağlanır. GIF'lerin hakları sahiplerine aittir.

## Kısayollar

| Her yerde | |
| --- | --- |
| `Ctrl+F9` | Çizim ile fare arasında geçiş |
| `Ctrl+F10` | Sayfayı temizle |
| `Ctrl+F11` | Ekran görüntüsü |

| Çizim açıkken | |
| --- | --- |
| `P` `B` `F` `L` | Kalem, fırça, fosforlu, lazer |
| `E` `S` `T` `V` `M` | Silgi, şekil, yazı, seçim, fare |
| `Shift` | Düz çizgi, kare, tam daire |
| Sağ tuş | Araç değiştirmeden sil |
| `Ctrl+Z` `Ctrl+Y` | Geri al, yinele |
| `Ctrl+V` `Ctrl+D` `Delete` | Görsel yapıştır, çoğalt, sil |
| `Ctrl+S` `Ctrl+O` | Çalışmayı kaydet, aç |
| `PageUp` `PageDown` | Önceki, sonraki sayfa |
| `Esc` | Fareye dön |

Bir araca ikinci kez basınca ayarları açılır.

## Linux notları

- En iyi sonuç X11 oturumunda alınır. Wayland oturumunda `Ctrl+F9` gibi her yerde çalışan kısayollar yalnızca FatihX öndeyken çalışır ve ekran görüntüsü için `gnome-screenshot`, `grim` veya `spectacle` gerekir.
- Pencere birleştirmesi (compositing) kapalı masaüstlerinde `xcompmgr` kendiliğinden başlatılır.
- Gizlenen araç çubuğu görev çubuğundaki FatihX düğmesiyle, görev çubuğu yoksa program yeniden açılınca geri gelir.

## Kaynaktan derleme

Yalnızca [Rust](https://rustup.rs) gerekir.

```sh
cargo run --release --features gif   # çalıştır
cargo test                           # testler
```

Linux'ta GIF penceresi ayrı bir programdır ve `libwebkit2gtk-4.1-dev` ister: `cargo build --release --features gif --bin fatihx-gif`. Kurulum dosyalarını [GitHub Actions](.github/workflows/build.yml) üretir.

## Lisans

Telif hakkı © 2026 Vanti-png. [GNU GPL v3 veya sonrası](LICENSE) ile lisanslıdır.

Programı kullanabilir, değiştirebilir ve dağıtabilirsin. Dağıtan herkes (para alsa bile) tam kaynak kodunu aynı lisansla vermek, telif ve lisans bildirimlerini korumak zorundadır. Kapalı kaynaklı bir kopyasını dağıtmak lisans ihlalidir. Program garantisizdir.

Kullanılan üçüncü taraf bileşenler [THIRD-PARTY.md](THIRD-PARTY.md) dosyasındadır.

FatihX bağımsız bir projedir; Fatih Kalem, FATİH Projesi veya Millî Eğitim Bakanlığı ile bağlantısı yoktur ve onların kodunu içermez.
