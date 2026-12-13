# FatihX

Akıllı tahtalar ve bilgisayarlar için modern, özgür bir ekran kalemi. Açık olan her şeyin (PDF, sunum, video, tarayıcı) üstüne çizer; GIF, sticker ve görsel ekler.

![FatihX ile kareli tahtada çizim, şekiller ve sticker'lar](docs/ekran.png)

## Özellikler

- **Kalemler:** kalem, basınca veya hıza duyarlı fırça, fosforlu, kendiliğinden kaybolan lazer. 24 hazır renk ve özel renk.
- **Sticker ve GIF:** 18 özgün hareketli sticker, 161 emoji, kendi GIF / PNG / JPG / WebP / SVG dosyaların. Dosyadan, panodan, bağlantıdan veya sürükleyip bırakarak eklenir; taşınır, büyütülür, döndürülür.
- **GIF arama:** Klipy, Giphy ve Tenor uygulamanın içinde açılır; GIF'e tıklayınca ekrana eklenir.
- **Şekiller:** 18 şekil; oklar, çokgenler, prizma, silindir, koni, koordinat düzlemi, sayı doğrusu.
- **Silgi:** sürterek silme veya nesneyi tümüyle silme. 100 adıma kadar geri alma.
- **Tahta:** beyaz, krem, siyah, yeşil, kareli, çizgili, noktalı ve nota zeminleri; çoklu sayfa.
- **Sunum araçları:** spot ışığı, perde, geri sayım sayacı.
- **Kaydetme:** ekran görüntüsü, ekrandan kesme, çok sayfalı PDF, yeniden açılabilen `.fatihx` dosyası.
- Çoklu dokunma, açık ve koyu tema, akıllı tahtalar için üç arayüz boyu.

Çizimlerin ve görsellerin bilgisayarında kalır. Uygulama yalnızca GIF aradığında veya bağlantıdan görsel eklediğinde internete bağlanır. GIF'lerin hakları sahiplerine aittir.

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

## Kaynaktan çalıştırma

Windows 10/11 ve Node.js 22 veya üstü gerekir.

```sh
npm install
npm start        # çalıştır
npm test         # testler
npm run dist     # dist/ içine kurulum ve taşınabilir exe üretir
```

İkonlar ve sticker'lar `npm run assets` ile yeniden üretilir.

## Lisans

Telif hakkı © 2026 Vanti-png. [GNU GPL v3 veya sonrası](LICENSE) ile lisanslıdır.

Programı kullanabilir, değiştirebilir ve dağıtabilirsin. Dağıtan herkes (para alsa bile) tam kaynak kodunu aynı lisansla vermek, telif ve lisans bildirimlerini korumak zorundadır. Kapalı kaynaklı bir kopyasını dağıtmak lisans ihlalidir. Program garantisizdir.

Kullanılan üçüncü taraf bileşenler [THIRD-PARTY.md](THIRD-PARTY.md) dosyasındadır.

FatihX bağımsız bir projedir; Fatih Kalem, FATİH Projesi veya Millî Eğitim Bakanlığı ile bağlantısı yoktur ve onların kodunu içermez.
