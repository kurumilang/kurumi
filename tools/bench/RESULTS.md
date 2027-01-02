# Kurumi dil karşılaştırması

Aynı Arch x86-64 makinesinde iki tur yapıldı; ikinci tur dil sırasını ters çevirdi. Hücrelerde **medyan / p95** ms yer alır. Desteklenen her iş yükünde dil başına 18 doğrulanmış algoritma örneği vardır. Başlangıç süreleri ayrı bir `startup` çalıştırmasının süreç duvar süresidir. Algoritma süreleri program içi saatle ölçülür ve başlangıcı içermez.

Girdiler: Fibonacci 2,000,000 tur; asal sayılar 2..30,000; sıralama 2,500 sayı; matris 70×70; string 100,000 bölme; dosya 500 × 16 KiB. Her çalıştırmada sonuç bağımsız oracle ile karşılaştırıldı.

| Dil / ayar | Derleme ilk / tekrar ms | Başlangıç ms | Fibonacci ms | Asal ms | Sıralama ms | Matris ms | String ms | Dosya ms | Tepe RSS MiB | İkili KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| assembly-default | 19.16 / 18.53 | 0.88 / 1.14 | 5.29 / 6.30 | 1.14 / 2.01 | — | — | — | — | 1.9 | 16 |
| gcc-O0 | 36.97 / 36.79 | 0.83 / 1.40 | 5.59 / 6.89 | 0.89 / 1.84 | 2.76 / 3.03 | 1.32 / 2.11 | 25.29 / 27.11 | 2.25 / 2.88 | 2.0 | 16 |
| gcc-O2 | 70.16 / 68.58 | 0.60 / 1.11 | 4.77 / 5.50 | 0.82 / 2.07 | 0.52 / 1.34 | 0.34 / 0.69 | 23.95 / 26.12 | 1.92 / 2.70 | 2.0 | 16 |
| clang-O0 | 50.71 / 49.71 | 0.89 / 2.49 | 8.24 / 10.29 | 1.19 / 1.67 | 2.75 / 5.20 | 1.11 / 1.78 | 24.60 / 27.65 | 2.17 / 3.75 | 2.0 | 16 |
| clang-O2 | 76.28 / 76.35 | 0.97 / 1.12 | 5.21 / 6.50 | 0.85 / 1.46 | 0.44 / 0.90 | 0.31 / 0.55 | 23.84 / 25.75 | 2.02 / 3.02 | 2.0 | 16 |
| cpp-O0 | 79.55 / 82.35 | 1.55 / 2.38 | 5.09 / 6.93 | 0.84 / 2.14 | 2.58 / 3.14 | 0.93 / 1.57 | 25.59 / 27.82 | 1.92 / 3.07 | 4.3 | 16 |
| cpp-O2 | 108.14 / 106.91 | 1.49 / 2.36 | 4.75 / 5.56 | 0.81 / 0.92 | 0.45 / 0.94 | 0.27 / 0.69 | 24.06 / 26.76 | 1.91 / 2.62 | 4.4 | 16 |
| rust-debug | 102.83 / 102.50 | 1.08 / 1.54 | 10.04 / 14.79 | 1.03 / 2.04 | 12.30 / 13.94 | 3.13 / 4.07 | 51.11 / 54.78 | 1.98 / 3.04 | 2.4 | 501 |
| rust-O2 | 187.05 / 187.20 | 1.12 / 1.48 | 5.15 / 7.09 | 0.72 / 1.44 | 0.43 / 0.95 | 0.29 / 0.79 | 9.12 / 10.61 | 2.04 / 2.88 | 2.4 | 459 |
| go-default | 127.76 / 103.57 | 1.72 / 2.38 | 5.02 / 6.28 | 0.82 / 1.30 | 0.39 / 0.97 | 0.40 / 0.98 | 19.77 / 23.65 | 6.55 / 7.77 | 7.7 | 2534 |
| python | — | 10.22 / 13.78 | 188.79 / 208.19 | 43.58 / 52.23 | 217.43 / 246.06 | 53.08 / 58.80 | 19.90 / 23.26 | 2.95 / 3.81 | 10.0 | — |
| node | — | 23.76 / 25.55 | 6.05 / 6.92 | 1.94 / 2.62 | 6.96 / 7.67 | 2.37 / 2.97 | 8.30 / 9.50 | 6.83 / 7.57 | 57.8 | — |
| kurumi-debug | 98.58 / 97.22 | 1.19 / 1.36 | 6.00 / 7.00 | 1.50 / 2.00 | 39.00 / 41.00 | 6.00 / 8.00 | 202.00 / 212.00 | 6.00 / 8.00 | 142.7 | 501 |
| kurumi-release | 99.02 / 102.46 | 1.13 / 1.43 | 6.00 / 8.00 | 1.00 / 2.00 | 20.00 / 22.00 | 4.00 / 4.00 | 182.00 / 193.00 | 7.00 / 8.00 | 142.7 | 493 |

Derleme sütunu iki turun ilk ve tekrar derlemelerinin medyanıdır; işletim sistemi önbelleği boşaltılmadı. NASM derlemesine GCC bağlama süresi dahildir. Python ve Node için native AOT derleme ya da ikili boyutu yazılmadı. C++ satırı aynı C uyumlu kaynağın `g++ -x c++` ile derlenmesidir. Assembly yalnızca eşdeğer düşük seviye Fibonacci ve asal sayı algoritmalarını kapsar. Kurumi release Cranelift `speed` ve destek C kodu `-O2` kullanır; debug Cranelift `none` kullanır. GCC/Clang/C++ `-O0` veya `-O2`, Rust `opt-level=0/2`, Go varsayılan ayardır. Kurumi algoritma saati 1 ms çözünürlüklüdür. String bölme API’lerinin bellek ayırma biçimleri farklıdır. Dosya okumaları aynı dosyada ve sıcak sayfa önbelleğiyle ölçüldü.

## Ortam ve ham kanıt

Ölçülen CLI sürümü `kurumi 0.1.0-alpha.1` ve ikili SHA-256: `aacc9daf5f8b457fecee0948597e2ff3e0a731f4e10a21810dbf3ad75e0f7cc7`. Kaynak ve ölçüm yardımcısı SHA-256 değerleri ham JSON dosyalarında. NASM, Arch `extra` deposunun imzası doğrulanmış 3.02-1 paketinden geçici dizine çıkarıldı; paket SHA-256 `3a749b14839e1ea665e42b991fa15dfb6e9fc871b8bf4f8a48a40b789edcf579`, imzalayan anahtar `E75CD4814A77AD943C7AB5A3E0959FEA8B550539`. Ölçümler release derlenmiş bir geliştirme CLI’siyle yapıldı; 0.1.0-alpha.2 yayımlanmış bir ikili değildir.
1. tur: AMD Ryzen 9 270 w/ Radeon 780M Graphics; profil `quiet`, governor `powersave`; sıcaklık 73000→83000 m°C; CPU0 frekansı 2354825→1923012 kHz; yük [1.4091796875, 1.49169921875, 1.20654296875]→[1.65771484375, 1.5419921875, 1.2294921875]. Sıcaklık ve frekans yalnızca tur başı/sonunda okunmuştur.
2. tur: AMD Ryzen 9 270 w/ Radeon 780M Graphics; profil `quiet`, governor `powersave`; sıcaklık 78000→80000 m°C; CPU0 frekansı 4803843→1100947 kHz; yük [1.765625, 1.56640625, 1.2392578125]→[1.90673828125, 1.61181640625, 1.26220703125]. Sıcaklık ve frekans yalnızca tur başı/sonunda okunmuştur.

Sürümler: nasm: `NASM version 3.02 compiled on Jun 30 2026`, gcc: `gcc (GCC) 16.2.1 20260810`, clang: `clang version 23.1.7`, g++: `g++ (GCC) 16.2.1 20260810`, rustc: `rustc 1.101.0 (4fe83d837 2026-12-22) (Arch Linux rust 1:1.101.0-1)`, go: `go version go1.27.5-X:nodwarf5 linux/amd64`, python: `Python 3.14.10`, node: `v26.15.1`, kurumi: `kurumi 0.1.0-alpha.1 (native Linux x86-64)`

## Gözlenen dar alanlar

Kurumi release sıralama, matris, string ve dosya okumada GCC `-O2` karşısında geridedir. String işinde tepe RSS yaklaşık 143 MiB düzeyindedir; diğer Kurumi işlerinde çok daha düşüktür. Sıralama ve matriste her `List` erişimi yerel destek işlevindeki sınır denetimi ve kopyalamadan geçer (`crates/native/src/support.c`, `kr_list_get_v1` / `kr_list_set_v1`). String bölme yeni liste ve parça nesneleri oluşturur (`kr_str_split_v1`); C satırındaki stack tamponlu `strtok_r` daha az ayırma yapar. Dosya okuma yolu `kr_fs_read_bytes_v1` içinde yol dönüştürme ve büyüyen tampon içerir. Bunlar kaynak incelemesine dayanan olası açıklamalardır; profil ölçümü olmadan tekil maliyet payları belirlenemez. Güvenlik denetimlerini kaldıran bir optimizasyon yapılmadı.

İki turda sıcaklık ve frekans değişti. Algoritma saatleri, özellikle Kurumi’nin milisaniye çözünürlüğü, kısa testlerde sınırlayıcıdır. Bu tablo aynı makinedeki yerel ölçümü gösterir; farklı makine veya üretim iş yükü için hız iddiası değildir.
