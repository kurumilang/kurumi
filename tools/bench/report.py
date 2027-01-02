"""Render the two counterbalanced raw benchmark runs as a Markdown table."""
import argparse
import json
import math
from pathlib import Path
import statistics

MODES = ('fib','prime','sort','matrix','string','file')

def describe(values):
    values=sorted(values)
    return statistics.median(values), values[math.ceil(.95*len(values))-1]

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('forward',type=Path)
    ap.add_argument('reverse',type=Path)
    ap.add_argument('output',type=Path)
    args=ap.parse_args()
    runs=[json.loads(p.read_text()) for p in (args.forward,args.reverse)]
    a,b=runs
    for key in ('source_sha256','expected','workloads','kurumi_binary_sha256'):
        if a[key]!=b[key]: raise ValueError(f'run mismatch: {key}')
    if set(a['results'])!=set(b['results']): raise ValueError('different language matrix')
    lines=['# Kurumi dil karşılaştırması', '',
      'Aynı Arch x86-64 makinesinde iki tur yapıldı; ikinci tur dil sırasını ters çevirdi. Hücrelerde **medyan / p95** ms yer alır. Desteklenen her iş yükünde dil başına 18 doğrulanmış algoritma örneği vardır. Başlangıç süreleri ayrı bir `startup` çalıştırmasının süreç duvar süresidir. Algoritma süreleri program içi saatle ölçülür ve başlangıcı içermez.', '',
      f'Girdiler: Fibonacci {a["workloads"]["fib"]:,} tur; asal sayılar 2..{a["workloads"]["prime"]:,}; sıralama {a["workloads"]["sort"]:,} sayı; matris {a["workloads"]["matrix"]}×{a["workloads"]["matrix"]}; string {a["workloads"]["string"]:,} bölme; dosya {a["workloads"]["file"]} × 16 KiB. Her çalıştırmada sonuç bağımsız oracle ile karşılaştırıldı.', '',
      '| Dil / ayar | Derleme ilk / tekrar ms | Başlangıç ms | Fibonacci ms | Asal ms | Sıralama ms | Matris ms | String ms | Dosya ms | Tepe RSS MiB | İkili KiB |',
      '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |']
    for name in ['assembly-default',*(n for n in a['results'] if n!='assembly-default')]:
        entries=[x['results'][name] for x in runs]
        if any(e['status']!='pass' for e in entries): raise ValueError(f'failed: {name}')
        compile_cell='—' if not entries[0]['compile_us'] else ' / '.join(f'{statistics.median(e["compile_us"][i] for e in entries)/1000:.2f}' for i in (0,1))
        def cell(mode,field='algorithm_us'):
            if any(e['samples'][mode]['status']!='pass' for e in entries): return '—'
            values=[r[field]/1000 for e in entries for r in e['samples'][mode]['raw']]
            median,p95=describe(values)
            return f'{median:.2f} / {p95:.2f}'
        rss=max(r['rss_kib'] for e in entries for mode in e['samples'].values() if mode['status']=='pass' for r in mode['raw'])/1024
        size=entries[0]['binary_bytes']
        lines.append('| '+' | '.join([name,compile_cell,cell('startup','wall_us'),*(cell(m) for m in MODES),f'{rss:.1f}',f'{size/1024:.0f}' if size else '—'])+' |')
    lines.extend(['','Derleme sütunu iki turun ilk ve tekrar derlemelerinin medyanıdır; işletim sistemi önbelleği boşaltılmadı. NASM derlemesine GCC bağlama süresi dahildir. Python ve Node için native AOT derleme ya da ikili boyutu yazılmadı. C++ satırı aynı C uyumlu kaynağın `g++ -x c++` ile derlenmesidir. Assembly yalnızca eşdeğer düşük seviye Fibonacci ve asal sayı algoritmalarını kapsar. Kurumi release Cranelift `speed` ve destek C kodu `-O2` kullanır; debug Cranelift `none` kullanır. GCC/Clang/C++ `-O0` veya `-O2`, Rust `opt-level=0/2`, Go varsayılan ayardır. Kurumi algoritma saati 1 ms çözünürlüklüdür. String bölme API’lerinin bellek ayırma biçimleri farklıdır. Dosya okumaları aynı dosyada ve sıcak sayfa önbelleğiyle ölçüldü.', '',
      '## Ortam ve ham kanıt', ''])
    lines.append(f'Ölçülen CLI sürümü `kurumi 0.1.0-alpha.1` ve ikili SHA-256: `{a["kurumi_binary_sha256"]}`. Kaynak ve ölçüm yardımcısı SHA-256 değerleri ham JSON dosyalarında. NASM, Arch `extra` deposunun imzası doğrulanmış 3.02-1 paketinden geçici dizine çıkarıldı; paket SHA-256 `3a749b14839e1ea665e42b991fa15dfb6e9fc871b8bf4f8a48a40b789edcf579`, imzalayan anahtar `E75CD4814A77AD943C7AB5A3E0959FEA8B550539`. Ölçümler release derlenmiş bir geliştirme CLI’siyle yapıldı; 0.1.0-alpha.2 yayımlanmış bir ikili değildir.')
    for index,x in enumerate(runs,1):
        h0,h1=x['host_before'],x['host_after']
        lines.append(f'{index}. tur: {h0["cpu"]}; profil `{h0["power_profile"]}`, governor `{h0["governor"]}`; sıcaklık {h0["temperature_millic"]}→{h1["temperature_millic"]} m°C; CPU0 frekansı {h0["frequency_khz"]}→{h1["frequency_khz"]} kHz; yük {h0["loadavg"]}→{h1["loadavg"]}. Sıcaklık ve frekans yalnızca tur başı/sonunda okunmuştur.')
    lines.extend(['','Sürümler: '+', '.join(f'{k}: `{v}`' for k,v in a['tool_versions'].items() if v), '',
      '## Gözlenen dar alanlar', '',
      'Kurumi release sıralama, matris, string ve dosya okumada GCC `-O2` karşısında geridedir. String işinde tepe RSS yaklaşık 143 MiB düzeyindedir; diğer Kurumi işlerinde çok daha düşüktür. Sıralama ve matriste her `List` erişimi yerel destek işlevindeki sınır denetimi ve kopyalamadan geçer (`crates/native/src/support.c`, `kr_list_get_v1` / `kr_list_set_v1`). String bölme yeni liste ve parça nesneleri oluşturur (`kr_str_split_v1`); C satırındaki stack tamponlu `strtok_r` daha az ayırma yapar. Dosya okuma yolu `kr_fs_read_bytes_v1` içinde yol dönüştürme ve büyüyen tampon içerir. Bunlar kaynak incelemesine dayanan olası açıklamalardır; profil ölçümü olmadan tekil maliyet payları belirlenemez. Güvenlik denetimlerini kaldıran bir optimizasyon yapılmadı.', '',
      'İki turda sıcaklık ve frekans değişti. Algoritma saatleri, özellikle Kurumi’nin milisaniye çözünürlüğü, kısa testlerde sınırlayıcıdır. Bu tablo aynı makinedeki yerel ölçümü gösterir; farklı makine veya üretim iş yükü için hız iddiası değildir.', ''])
    args.output.write_text('\n'.join(lines))
    print(args.output)

if __name__=='__main__': main()
