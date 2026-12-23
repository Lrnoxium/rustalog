# Rustalog

GitHub'daki Rust programlarını tek tıkla kuran, sade bir masaüstü mağazası. Kendisi de Rust ile yazıldı; tek bir `.exe` dosyası, kurulum istemez.

[English](README.md)

![Rustalog'un ana ekranı](assets/ekran.png)

## İndir

**[Son sürümü indir](https://github.com/Lrnoxium/rustalog/releases/latest)**

1. **Assets** altından sistemine uygun dosyayı indir: `…-windows-msvc.zip` ya da `…-linux-gnu.tar.gz`.
2. Arşivi çıkar, `rustalog.exe` dosyasını aç (Linux'ta `rustalog`).
3. Windows ilk açılışta **"Windows kişisel bilgisayarınızı korudu"** diyebilir, çünkü uygulama imzasız. **Ek bilgi**'ye, sonra **Yine de çalıştır**'a bas.

64 bit Windows 10 ya da 11, ya da 64 bit bir Linux masaüstü gerekir.

## Ne yapar?

- **Bulur.** GitHub'daki Rust depolarını 38 rafa ayırır, arar. Arama kutusuna depo adresi de yapıştırabilirsin.
- **Kurar.** Geliştiricinin yayımladığı paketler arasından bilgisayarına uyanı seçer, indirir, doğrular, açar.
- **Derler.** Hazır paket yoksa programı kaynak kodundan derler. Bilgisayarda Rust yoksa kendi klasörüne indirmeyi önerir.
- **Çalıştırır.** Terminal araçları her terminalden adıyla çalışır, pencereli programlar Başlat menüsüne eklenir.
- **Dört dil bilir.** İngilizce açılır; ayarlardan Türkçe, Azerice ya da Rusça seçilir ve seçim hatırlanır.
- **Günceller ve kaldırır.** Yeni sürüm çıkınca haber verir. Kaldırınca kurduğu dosyaları siler. Kendi kurulum penceresiyle gelen programlar Windows ayarlarından kaldırılır.

## Bilmen gerekenler

- **Her Rust deposu bir program değildir.** `serde` ya da `tokio` gibi depolar kütüphanedir; Rustalog bunları kurmaz, kütüphane olduklarını söyler.
- **Rustalog paketlerin içini denetlemez.** Dosyalar doğrudan geliştiricinin GitHub sayfasından gelir. İndirilen dosya, varsa GitHub'ın verdiği SHA-256 özetiyle karşılaştırılır; bu, dosyanın yolda bozulmadığını gösterir, güvenli olduğunu değil. 50'den az yıldızı olan ya da son 30 günde açılmış depolarda kurmadan önce bir kez sorar.
- **Kaynaktan derleme her projede işe yaramaz.** C derleyicisi, CMake ya da sistem kütüphanesi isteyen projeler Rustalog'un indirdiği araçlarla derlenmeyebilir.
- **GitHub'ın istek sınırı vardır.** Hesapsız kullanımda saatte 60 kurulum, dakikada 10 arama. Rafların ilk sayfası uygulamayla geldiği için raflar arasında gezmek bu sınırdan yemez. Sınır dolunca Rustalog ne kadar bekleneceğini yazar. Artırmak için `GITHUB_TOKEN` ortam değişkenini tanımla.

## Dosyalar nerede?

| | Windows | Linux |
| --- | --- | --- |
| Programlar | `%LOCALAPPDATA%\Rustalog\apps` | `~/.local/share/rustalog/apps` |
| Terminal komutları | `%LOCALAPPDATA%\Rustalog\bin` | `~/.local/bin` |
| Rustalog'un Rust araçları | `%LOCALAPPDATA%\Rustalog\rust` | `~/.local/share/rustalog/rust` |

Rustalog'u silmek için önce kurduğun programları kaldır, sonra `Rustalog` klasörünü ve `rustalog.exe` dosyasını sil.

## Derlemek

```
cargo run --release
```

Rust 1.95 ya da yenisi gerekir. Testler internet istemez; GitHub'ı taklit eden küçük bir sunucu kullanır:

```
cargo test
```

Kurulum motorunu arayüz olmadan denemek için:

```
cargo run --example kur -- BurntSushi/ripgrep
```

`v0.4.0` gibi bir etiket gönderdiğinde GitHub Actions Windows ve Linux paketlerini derleyip sürüm sayfasına koyar.

## Kodda yol bulmak

| Dosya | Görevi |
| --- | --- |
| `src/github.rs` | Arama, sürüm listesi, indirme |
| `src/pick.rs` | Paketler arasından bilgisayara uyanı seçme |
| `src/archive.rs` | Paketi açma, içindeki programları bulma |
| `src/install.rs` | Kurma, derleme, güncelleme, kaldırma |
| `src/platform.rs` | PATH, kısayollar, terminal: Windows ve Linux'a özgü işler |
| `src/i18n.rs`, `src/lang.rs` | Dil seçimi, Azerice ve Rusça metinler |
| `src/shelves.rs` | Raflar ve önbellekleri |
| `src/app.rs` | Uygulamanın durumu ve kullanıcının yaptıkları |
| `src/home.rs`, `src/ui.rs` | Ana sayfa, raf listesi, listeler ve düğmeler |

Çeviri düzeltmek için `src/lang.rs` tablosuna bak. Yeni bir metin eklenip çevirisi unutulursa `cargo test` uyarır.

Yeni raf eklemek için `src/shelves.rs` dosyasındaki `SHELVES` listesine bir GitHub konusu yaz, sonra `cargo run --example raflar` ile hazır listeleri tazele.

En çok işe yarayacak katkı: Rustalog'un yanlış dosyayı seçtiği bir depo bulursan sürümdeki dosya adlarını `tests/veri/surum-listeleri.txt` dosyasına ekle ve `src/pick.rs` içindeki puanlamayı düzelt.

## Lisans

[MIT](LICENSE). Yazı tipleri SIL Open Font License ile dağıtılır: [Barlow](assets/fonts/OFL-Barlow.txt) ve Rusça için [Sofia Sans](assets/fonts/OFL-SofiaSans.txt). Sofia Sans dosyaları yalnızca Kiril harflerini içerecek biçimde küçültüldü ve Rus harf biçimleri varsayılan yapıldı.

Rustalog bağımsız bir projedir; GitHub ya da Rust Foundation ile bağlantısı yoktur, onlar tarafından onaylanmamıştır.
