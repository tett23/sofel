# TrueType の tricky の判定をフェイスごとに一度にした前後の計測

2026-12-07 に、[ADR 0166](../adr/0166-decide-truetype-trickiness-once-per-face.md) の実装の前と後を、同じ機械で交互に測った。
前（A）は `f7ba9fb0`、後（B）は `c5f2fd90` である。
どちらも `bench/src/main.rs` は `c5f2fd90` のものを使い、計測の項目をそろえた。

## 条件

機械は Apple M1 Max（10コア）、macOS 27.0、Rust 1.99.1 である。
ベンチマークは `cargo build --release --manifest-path bench/Cargo.toml` で作り、FreeType と HarfBuzz は `bench/build-c.sh` で作った。
同じ機械では、ほかのエージェントのビルドやテストが同時に動いていた可能性がある。
ほかのタイミングの計測とは、ロックで重ならないようにした。

各回は、次の3つの絞り込みで `sofel-bench` を順に動かした。

```sh
sofel-bench --filter "hint 16px" --testdata target/testdata
sofel-bench --filter "outlines new" --testdata target/testdata
sofel-bench --filter "raster 24px" --testdata target/testdata
```

順は A、B、B、A で、これを2巡（R1 と R2）行った。
値は、ハーネスが返す1呼び出しあたりの時間の中央値（µs）である。
項目は次のとおりである。

- `native hint 16px normal`: glyf のフォントの全グリフを、保持した `Outlines` で1グリフずつ `load_truetype_v40` で読む。この変更で足した。
- `native hint 16px first load`: `Outlines::new` と、`a` のグリフ1つの `load_truetype_v40`。この変更で足した。
- `autohint 16px normal`: 全グリフを1グリフずつ `load_auto_hinted` で読む。
- `outlines new`: `Outlines::new` だけ。この変更で足した。
- `raster 24px`: ヒンティングをしない輪郭の描画（`sofel_glyph_render::render`）。

## 結果

R1 の1回目の A と R2 の4回目の A は、外乱を受けたとみなし、要約の列から除いた。
この2回では、この変更が触れない `raster 24px` の値が、ほかの回の1.3倍から2.3倍だったからである。
要約の A は R1 の4回目と R2 の1回目の平均、要約の B は4回の B の中央値である。

| 項目 | フォント | R1 A | R1 B | R1 B | R1 A | R2 A | R2 B | R2 B | R2 A | 要約 A | 要約 B |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| autohint 16px normal | AdobeVFPrototype | 6330.9 | 4444.3 | 4444.5 | 4456.6 | 4427.4 | 4442.4 | 4519.5 | 4520.4 | 4442.0 | 4444.4 |
| autohint 16px normal | Comfortaa-Regular-new | 11161.5 | 3583.4 | 3650.8 | 7112.8 | 7189.3 | 3691.4 | 3667.4 | 7250.9 | 7151.1 | 3659.1 |
| autohint 16px normal | NotoNastaliqUrdu-Regular | 9986.2 | 4720.7 | 4872.0 | 8053.1 | 7756.1 | 4822.0 | 4771.3 | 7977.7 | 7904.6 | 4796.6 |
| autohint 16px normal | NotoSerifMyanmar-Regular | 7845.3 | 5559.6 | 5537.7 | 5511.5 | 5466.5 | 5584.2 | 5626.4 | 5557.3 | 5489.0 | 5571.9 |
| autohint 16px normal | Roboto-Regular | 54192.0 | 11086.0 | 11066.6 | 17711.4 | 17914.9 | 11026.3 | 11204.3 | 18182.7 | 17813.2 | 11076.3 |
| autohint 16px normal | RobotoFlex-Variable | 202188.4 | 3050.2 | 3069.1 | 171242.5 | 171294.1 | 3081.2 | 3115.8 | 200797.6 | 171268.3 | 3075.1 |
| autohint 16px normal | SourceHanSans-Regular_subset | 188427.0 | 171095.5 | 172932.7 | 172059.9 | 170486.0 | 171852.5 | 173264.3 | 337695.1 | 171273.0 | 172392.6 |
| autohint 16px normal | SourceSansPro-Regular | 11794.4 | 10087.0 | 10129.2 | 9861.5 | 9998.7 | 9921.8 | 10065.6 | 10025.2 | 9930.1 | 10076.3 |
| autohint 16px normal | SourceSerifVariable-Roman | 39695.8 | 6987.0 | 7020.7 | 26983.5 | 27142.2 | 7047.5 | 7043.9 | 26815.8 | 27062.8 | 7032.3 |
| native hint 16px first load | Comfortaa-Regular-new | 72.2 | 47.2 | 47.7 | 51.3 | 51.1 | 48.1 | 48.4 | 52.3 | 51.2 | 47.9 |
| native hint 16px first load | NotoNastaliqUrdu-Regular | 3.5 | 1.0 | 1.0 | 3.0 | 3.0 | 1.1 | 1.0 | 3.0 | 3.0 | 1.0 |
| native hint 16px first load | Roboto-Regular | 10.3 | 1.9 | 1.9 | 3.4 | 3.5 | 2.0 | 1.9 | 3.5 | 3.5 | 1.9 |
| native hint 16px first load | RobotoFlex-Variable | 251.9 | 6.1 | 6.0 | 179.1 | 180.2 | 7.9 | 6.1 | 177.4 | 179.6 | 6.1 |
| native hint 16px first load | SourceSerifVariable-Roman | 22.5 | 3.4 | 3.5 | 15.9 | 15.8 | 3.8 | 3.5 | 51.1 | 15.9 | 3.5 |
| native hint 16px normal | Comfortaa-Regular-new | 78748.0 | 45506.9 | 46573.7 | 49167.6 | 49278.2 | 46135.6 | 46138.2 | 50160.8 | 49222.9 | 46136.9 |
| native hint 16px normal | NotoNastaliqUrdu-Regular | 5599.3 | 2074.7 | 2076.4 | 5200.6 | 5203.9 | 2103.3 | 2115.0 | 5304.9 | 5202.2 | 2089.9 |
| native hint 16px normal | Roboto-Regular | 37804.5 | 5020.3 | 4999.8 | 11743.9 | 11908.9 | 5083.2 | 5124.6 | 11859.4 | 11826.4 | 5051.8 |
| native hint 16px normal | RobotoFlex-Variable | 169189.5 | 1592.9 | 1569.5 | 169386.0 | 169037.6 | 1598.8 | 1617.6 | 171070.9 | 169211.8 | 1595.8 |
| native hint 16px normal | SourceSerifVariable-Roman | 38283.2 | 2948.4 | 2953.3 | 23097.2 | 22890.6 | 2975.7 | 3010.8 | 76858.5 | 22993.9 | 2964.5 |
| outlines new | AdobeVFPrototype | 23.4 | 7.9 | 7.8 | 7.8 | 7.8 | 7.9 | 7.9 | 22.4 | 7.8 | 7.9 |
| outlines new | Comfortaa-Regular-new | 0.1 | 0.7 | 0.9 | 0.1 | 0.1 | 0.7 | 0.9 | 0.2 | 0.1 | 0.8 |
| outlines new | NotoNastaliqUrdu-Regular | 0.1 | 0.7 | 0.9 | 0.1 | 0.1 | 0.7 | 0.9 | 0.2 | 0.1 | 0.8 |
| outlines new | NotoSerifMyanmar-Regular | 12.8 | 4.8 | 4.8 | 4.8 | 4.8 | 4.8 | 4.8 | 15.8 | 4.8 | 4.8 |
| outlines new | Roboto-Regular | 0.1 | 0.5 | 0.6 | 0.1 | 0.1 | 0.5 | 0.6 | 0.3 | 0.1 | 0.6 |
| outlines new | RobotoFlex-Variable | 0.1 | 4.5 | 6.4 | 0.1 | 0.1 | 4.5 | 6.6 | 0.2 | 0.1 | 5.5 |
| outlines new | SourceHanSans-Regular_subset | 134.2 | 58.3 | 57.5 | 57.5 | 57.2 | 57.7 | 57.8 | 103.4 | 57.4 | 57.8 |
| outlines new | SourceSansPro-Regular | 13.9 | 8.2 | 8.2 | 8.2 | 8.2 | 8.2 | 8.3 | 33.6 | 8.2 | 8.2 |
| outlines new | SourceSerifVariable-Roman | 0.1 | 1.5 | 1.9 | 0.1 | 0.1 | 1.5 | 1.9 | 0.1 | 0.1 | 1.7 |
| raster 24px | AdobeVFPrototype | 7479.8 | 3919.9 | 3918.2 | 3969.8 | 3924.9 | 3951.7 | 3939.8 | 5575.1 | 3947.4 | 3929.9 |
| raster 24px | Comfortaa-Regular-new | 2108.9 | 2072.9 | 2061.1 | 2097.4 | 2075.5 | 2076.0 | 2099.3 | 2899.9 | 2086.4 | 2074.4 |
| raster 24px | NotoNastaliqUrdu-Regular | 2871.1 | 2781.1 | 2799.7 | 2795.3 | 2816.9 | 2847.3 | 2812.8 | 3972.1 | 2806.1 | 2806.2 |
| raster 24px | NotoSerifMyanmar-Regular | 5677.7 | 4041.9 | 4045.5 | 4053.2 | 4054.8 | 4062.9 | 4067.0 | 5705.2 | 4054.0 | 4054.2 |
| raster 24px | Roboto-Regular | 6211.5 | 6141.6 | 6157.8 | 6176.6 | 6154.1 | 6263.9 | 6208.8 | 7831.9 | 6165.4 | 6183.3 |
| raster 24px | RobotoFlex-Variable | 6613.2 | 6462.7 | 6447.7 | 6482.6 | 6427.8 | 6565.5 | 6442.9 | 10602.3 | 6455.2 | 6455.2 |
| raster 24px | SourceHanSans-Regular_subset | 94186.8 | 91914.8 | 92556.1 | 92303.2 | 91834.9 | 93267.7 | 95403.5 | 107245.5 | 92069.0 | 92911.9 |
| raster 24px | SourceSansPro-Regular | 13102.3 | 7099.7 | 7047.4 | 7064.0 | 7116.9 | 7090.4 | 7054.0 | 11152.7 | 7090.4 | 7072.2 |
| raster 24px | SourceSerifVariable-Roman | 3343.9 | 3230.9 | 3225.4 | 3231.7 | 3232.7 | 3224.5 | 3294.3 | 7512.0 | 3232.2 | 3228.2 |

## 読み取り

ネイティブのヒンティングの単体描画は、測った5つの glyf のフォントのすべてで短くなった。
RobotoFlex-Variable では 169,212 µs から 1,596 µs に、Roboto-Regular では 11,826 µs から 5,052 µs になった。
フェイスを作って1グリフを読む `first load` は、RobotoFlex-Variable で 179.6 µs から 6.1 µs になった。

自動ヒンティングの単体描画は、glyf のフォントで短くなった。
RobotoFlex-Variable では 171,268 µs から 3,075 µs になった。
一方で CFF のフォントは tricky の判定をしないので、差は揺れの中にとどまった。

輪郭だけの描画（`raster 24px`）には、揺れを超える差が無かった。

しかし、`Outlines::new` は glyf のフォントで遅くなった。
Comfortaa-Regular-new、NotoNastaliqUrdu-Regular、Roboto-Regular、SourceSerifVariable-Roman では 0.1 µs から 0.6〜1.7 µs に、RobotoFlex-Variable では 0.1 µs から 5.5 µs になった。
この増分は、[ADR 0166](../adr/0166-decide-truetype-trickiness-once-per-face.md) のトレードオフに書いた、`name` の表の一度の走査である。
CFF のフォントは判定をしないので、`Outlines::new` に差が無かった。
