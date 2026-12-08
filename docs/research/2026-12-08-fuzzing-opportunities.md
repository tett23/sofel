# fuzzing を強める余地の調査

sofel の fuzz の今の作りを調べ、どこを変えると効果がありそうかを整理した。
2026-12-08 の 2 回のセキュリティの監査（[1 回目](../audits/2026-12-08-security-audit.md)、[2 回目](../audits/2026-12-08-security-audit-2.md)）は、資源の枯渇と panic を 9 件見つけたが、どれも fuzz は見つけていなかった。
この文書では、fuzz の対象の呼ぶ関数が問題の箇所まで進めることを「入口に届く」と呼ぶ。
また、libFuzzer が変異の元にする初めの入力の集まり（seed corpus）を「種の入力」と呼ぶ。

結論として、見つけられなかった原因は二つに分かれる。
入口に届いていなかったもの（自動ヒンタ、Type 1、TrueType のヒント）は、fuzz の対象が無いことが原因だった。
これは [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) が対象を足すと決めている。
入口に届いていたのに見つけられなかったもののうち、複合グリフは `-timeout` が長いことと種の入力が無いことが、PCF は種の入力と辞書が無いことが原因だと、実験で確かめた。
CFF の確保は `-rss_limit_mb` が大きいことが原因だと推測するが、実験していない。
OT-SVG の gzip は、再現に `-max_len` を超える入力が要るので、fuzz では見つけにくい。
ただし、[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) は `-timeout` と `-rss_limit_mb` を既定のままにすると決めており（`:93-94`）、この調査の実験の結果とぶつかる。

## 調査の方法と表記

調査は 2026-12-08 に、main の `589b9ed6` で行った。
書いた後に、main には [ADR 0176](../adr/0176-type1-charstring-limits.md) と [ADR 0178](../adr/0178-pin-ci-tools-and-ignore-agent-files.md) の実装が入った（`dbcd2f31`）。
この文書が引く [ADR 0179](../adr/0179-bound-composite-glyphs-and-outline-points.md)、[ADR 0180](../adr/0180-truetype-loop-and-jump-limits.md)、[ADR 0181](../adr/0181-bound-ot-svg-documents.md) は、この文書と同じブランチで採択したもので、まだ実装していない。
上流は、HarfBuzz `4cbeba18e`、freetype2-testing `db8ae87`、fontations `e5e7f433` を読んだ。
freetype2-testing は blob を取らない clone（`~/repositories/src/github.com/freetype/freetype2-testing.git`）で、ファイルの名前と数だけを確かめ、中身は読んでいない。
実験は、`fuzz/` をリポジトリの外に写し、依存のパスだけを書き換えて、`cargo +nightly-2026-11-01 fuzz` で動かした。
手元の既定の nightly（rustc 1.97、2026-04-18）では、各 crate が rustc 1.99 を求めるので、ビルドできなかった。
種の入力には、2 回目の監査が作った入力を使った。

確かめられなかったことは「未確認」と書き、末尾にまとめた。
推測は「推測」と書いて、確かめた事実と分けた。

## 1. 今の fuzz の作り

fuzz の対象は 25 個で、どれも `fuzz/src/lib.rs`（1789 行）か `fuzz/src/location.rs`（76 行）の `check_<名前>` を一つ呼ぶ。
対象と、それが通る主な経路は次のとおりである。

| 対象 | 入口 | 主な経路 |
| --- | --- | --- |
| cmap、metrics、os2、name、post、vorg、base、math | `lib.rs:30` ほか | `sofel_read` の各表の読み込みと検証 |
| font | `lib.rs:100` | `FontFile::new` から sfnt、コレクション、dfont（64 面まで） |
| gvar、variation_store、feature_variations | `lib.rs:129`、`:314`、`:520` | 可変フォントの表と、FreeType 流の gvar の適用（`:174`） |
| outline | `lib.rs:562` | `Outlines::draw` を Unscaled と 16 px で、ラスタライザまで。先頭の 256 グリフ。ヒント無し（`:570-598`） |
| cff | `lib.rs:890` | CFF と CFF2 の検証と輪郭。sfnt を組み立てて渡す（`:1016`） |
| gdef、gsub、gpos | `lib.rs:1315`、`:1325`、`:1338` | レイアウトの表の検証 |
| shape、deserialize | `lib.rs:1360`、`:1439` | シェーピングと、バッファの読み書き |
| subset、repack | `lib.rs:1502`、`:1556` | サブセットと、その出力の検証。repacker |
| location | `location.rs:5` | 軸座標の 4 つの指定、シェーピング、全グリフの `Outlines::draw`、`sofel_color::paint_recording_at`（`:68`） |
| type1_validators | `lib.rs:1713` | PFA、PFB、CID、Type42、AFM、PFM の検証とパース。`Type1Face::new` まで |
| bitmap_validators | `lib.rs:1747` | BDF、PCF、WinFont の検証とパース |
| container | `lib.rs:1774` | gzip、LZW、bzip2、WOFF、WOFF2 の展開 |

辞書（`*.dict`）は一つも無い。
リポジトリで追跡しているコーパスは 13 件で、7 つの対象にしか無い（`git ls-files fuzz/corpus`）。
outline、bitmap_validators、type1_validators を含む 18 の対象は、種の入力を持たない。

CI は、変更ごとに各対象を `cargo +nightly fuzz run <対象> -- -max_total_time=60 -max_len=20000` で動かす（`.github/workflows/ci.yml:538`）。
`-timeout`、`-rss_limit_mb`、`-malloc_limit_mb` は指定していないので、libFuzzer の既定（一つの入力に 1200 秒、2048 MB）になる。
cargo-fuzz の既定のビルドは、AddressSanitizer、`debug-assertions`、`overflow-checks` を有効にしている。

[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) と 1 回目の監査の指摘 3 は、`fuzz/src/lib.rs` が sofel-color を使っていないと書く（`0177:24`）。
これは正しいが、別のファイルの location の対象は `paint_recording_at` を呼び（`location.rs:68`）、COLR と OT-SVG の塗りに届く（`crates/sofel-color/src/lib.rs:141-148`、`paint.rs:193-197`）。
そのため、OT-SVG の展開は今も location の対象で通る。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) の color の対象が新しく足すのは、`layers` による層の取り出しと、既定の位置での `paint_recording` の描画である。

## 2. 監査の指摘を見つけられなかった理由

監査の指摘ごとに、今の fuzz が見つけられなかった理由を、コードと実験で確かめた。
9 件のうち、1 回目の指摘 4（C の ABI の panic と確保の失敗）と 5（CLI の解凍の上限）は、[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) が fuzz の対象の外とした C の ABI と CLI にあるので、表から外した。

| 監査の指摘 | 入口に届くか | 見つけられなかった理由 |
| --- | --- | --- |
| 自動ヒンタの cmap（1 回目の 1） | 届かない | ヒントを呼ぶ対象が無い |
| Type 1 の charstring（1 回目の 2） | 届かない | type1_validators は `Type1Face::new` までで、charstring を実行しない |
| 複合グリフ（2 回目の 1） | outline と location で届く | 種が無く、`-timeout` が 1200 秒で、遅い入力は失敗にならない |
| TrueType のループ（2 回目の 2） | 届かない | ヒントを呼ぶ対象が無い |
| OT-SVG の gzip（2 回目の 3） | location で届く | 再現に 1.5 MB の入力が要り、`-max_len=20000` で切られる |
| PCF のあふれ（2 回目の 4） | bitmap_validators で届く | 特定の 4 バイトの値が要り、PCF の種も辞書も無い |
| CFF の確保（2 回目の 6） | cff で届く | 確保のピーク 344 MB は `-rss_limit_mb` の 2048 MB より小さく、失敗にならない（推測、実験していない） |

実験の結果は次のとおりである。

- outline に、複合グリフの鎖（深さ 16、932 B）を種として与え、CI と同じ設定で動かした。
  一つの入力に 14 秒かかり、`slow-unit` を二つ書いたが、終了コードは 0 だった。
  同じ種に `-timeout=10` を足すと、`libFuzzer: timeout after 12 seconds` で失敗した。
- 同じ鎖の深さ 24（1188 B）を種にすると、CI の設定でも `out-of-memory (used: 2730Mb; limit: 2048Mb)` で失敗した。
  ただし、一つ目の種の実行だけで 299 秒かかり、`-max_total_time=60` を大きく超えた。
  libFuzzer は `max_total_time` を入力の合間にしか見ない。
- bitmap_validators に、監査の PCF の入力を種として与えると、`noalloc/pcf.rs:353` の panic で失敗した。
  `tests/data/mono.pcf` を種にして CI の設定で 61 秒動かすと、147,236 回の実行で見つからなかった。
- location に、監査の OT-SVG の gzip の入力（1.5 MB）を一つだけ与えると、2 GiB の確保で out-of-memory になった。
  同じ種を `-max_len=20000` で動かすと、入力が切られて見つからなかった。

この結果から言えるのは、複合グリフの鎖は、種の入力と `-timeout` があれば失敗にできたことである。
PCF は、監査の入力そのものを種にしたときだけ見つかり、変異で見つけたわけではない。
OT-SVG の gzip は、どの設定でも見つかっていない。
一方で、一つの入力が数分かかる入力は、CI の 60 秒の枠を大きく超えて CI を止める。
そのため、`-timeout` を下げることは、見つけるためと、CI を止めないための両方に要る。

上限を下げたときに正しい入力が失敗しないかも、種だけを流して確かめた。
`target/testdata/harfbuzz/test` の `fuzzing/fonts`、`api/fonts`、`shape/data/in-house/fonts`、`subset/data/fonts`（1143 のファイル、うち一つは空）を種にして、`<対象> -runs=0 -max_len=20000 -timeout=10 -rss_limit_mb=<M> -malloc_limit_mb=<M> <四つのディレクトリ>` を動かした。

| 対象 | M | 終了コード | 時間 | libFuzzer の最後の行 |
| --- | --- | --- | --- | --- |
| outline | 512 | 0 | 46 秒 | `#1143 DONE cov: 7142 ft: 24724 corp: 451/2176Kb lim: 20000 exec/s: 25 rss: 104Mb` |
| outline | 256 | 0 | 93 秒 | `#1143 DONE cov: 7142 ft: 24724 corp: 451/2175Kb lim: 20000 exec/s: 12 rss: 104Mb` |
| location | 512 | 0 | 0 秒 | `#1143 DONE cov: 52 ft: 52 corp: 4/8814b lim: 8771 exec/s: 0 rss: 79Mb` |
| location | 256 | 0 | 3 秒 | `#1143 DONE cov: 52 ft: 52 corp: 4/8814b lim: 8771 exec/s: 1143 rss: 80Mb` |

どちらの対象でも、libFuzzer は `INFO: seed corpus: files: 1142` と表示した。
`outline` は、256 MB の上限でも失敗しなかったが、種を流すだけで 60 秒の枠の大半を使った。
`location` は入力の先頭を軸の座標として読むので、フォントのファイルをそのまま種にしても `cov: 52` にとどまった。

## 3. 効果がありそうな工夫

効果が大きく手間の小さいものから並べる。
どれも、入れるには ADR が要る。

### 3.1 資源の上限を失敗にする設定

`-timeout` を数秒から 10 秒ほどに、`-rss_limit_mb` と `-malloc_limit_mb` を数百 MB に下げると、資源の枯渇を失敗として報告できる。
`-rss_limit_mb` はプロセスの常駐の大きさ（RSS）の上限で、`-malloc_limit_mb` は一回の確保の大きさの上限である（libFuzzer の文書）。
2 節の実験では、`-timeout=10` だけで、複合グリフの鎖をすぐに失敗にできた。
CFF の確保のピーク（344 MB）を拾うには、`-rss_limit_mb` を 256 ほどにする必要がある（推測）。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) はこれらを既定のままと決めているので、変えるには [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) を変える ADR が要る。

HarfBuzz は、確保を確率で失敗させるアロケータを fuzz のビルドだけに入れている（`src/failing-alloc.c:45`、`test/fuzzing/hb-fuzzer.hh:28-36`、`test/fuzzing/meson.build:27`）。
sofel では、確保を数えるアロケータで、一回の読み込みの確保に予算を assert する形が考えられる。
監査のハーネスも、1 回目は確保を数えるアロケータを、2 回目は 3 GiB を超える確保を断るアロケータを使って指摘を見つけた。
[ADR 0179](../adr/0179-bound-composite-glyphs-and-outline-points.md) の I5 と [ADR 0181](../adr/0181-bound-ot-svg-documents.md) の I4 は、確保の上限を不変条件にしているので、それを fuzz でも assert できる（推測）。

`-max_len` は、HarfBuzz の README の起動例が 2048 を使う（`test/fuzzing/README.md:13`）。
sofel の 20000 は大きいほうで、OT-SVG の gzip のような伸長の攻撃は、どちらの値でも失敗を起こせない。
伸長の攻撃は、fuzz ではなく、[ADR 0181](../adr/0181-bound-ot-svg-documents.md) の境界のテストで確かめるほうが確かである（推測）。

### 3.2 種の入力

手元の `target/testdata` には、種に使えるフォントが多くある（`fd -t f . <場所> | wc -l`）。

| 場所 | ファイルの数 |
| --- | --- |
| `harfbuzz/test/fuzzing/fonts` | 532 |
| `harfbuzz/test/api/fonts` | 247 |
| `harfbuzz/test/shape/data/in-house/fonts` | 255 |
| `harfbuzz/test/subset/data/fonts` | 109 |

`harfbuzz/test/fuzzing/fonts` の 532 のうち、`.ttf` と `.otf` は 23 だけで、残りの多くは拡張子を持たない。
1 回目の監査の自動ヒンタの 4 GiB の確保は、この拡張子の無いフォントで出た。
そのため、種は拡張子で絞らず、ディレクトリごと渡す。
freetype2-testing の corpora には 771 のファイルがあり、COLRv1 が 381、旧形式が 122 である。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) は、`target/testdata` を初めのコーパスにする手順を書くと決めている（`:82`）。
今は、CI の変更ごとの実行がこの種を使わないので、18 の対象は空のコーパスから始まる。
変更ごとの実行でも、種を `actions/cache` か `target/testdata` から渡すと、60 秒の枠でも深い経路に届く見込みがある（推測）。

PCF、BDF、Type 1、PFR、FNT の種は、HarfBuzz の fuzzing のフォントにはほとんど無い（未確認）。
これらは、`crates/*/tests/data` のテスト用のフォントを種にするのが手近である。

### 3.3 辞書

辞書は、特定のバイト列を要する経路に届きやすくする。
freetype2-testing は `fuzzing/settings/oss-fuzz/bdf.dict` と `type1.dict` を持つ。
HarfBuzz と fontations は辞書を持たない。
sofel では、次の辞書が考えられる（推測）。

- PCF と BDF の性質の名前（`POINT_SIZE`、`RESOLUTION_Y`、`PIXEL_SIZE` など）。
  2 回目の監査の PCF のあふれは、これと大きな 4 バイトの値の組み合わせで届く。
- Type 1 と CID の演算子と鍵（`/Subrs`、`/CharStrings`、`callothersubr`、`eexec`）。
- sfnt の表のタグ。

### 3.4 構造を意識した入力

sfnt は表の目録とオフセットを持つので、一様なバイト列の変異では、正しいフォントの形を保ちにくい。
sofel の cff の対象は、すでに入力から sfnt を組み立てている（`lib.rs:1016`）。
fontations は、`#[derive(Arbitrary)]` で、タグごとの表からフォントを組み立てる（`fuzz/fuzz_targets/fuzz_ift_patch_group.rs:20-35`）。
`arbitrary` 1.5.0 は、sofel の `fuzz/Cargo.lock` にすでに推移的に入っている。
glyf、loca、maxp、head を組み立てる outline の対象を足すと、複合グリフの形に届きやすくなる（推測）。

HarfBuzz は、入力の末尾のバイトで設定を選ぶ（`hb-shape-input.hh:244-262`）。
fontations の skrifa_outline は、サイズ、軸、ヒントの有無と方式、メモリの扱いの組み合わせを、cmap に載るグリフで回す（`fuzz_skrifa_outline.rs:104-196`）。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) の hint の対象（v40、v35、mono、自動、CFF、12 と 16 px）も同じ形である。

### 3.5 [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) の外の入口

[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) が足すと決めた対象（hint、type1、pfr、bitmap_face、color、bitmap、png、svg、outline の拡張）のほかに、次の入口は fuzz が通らない。

| 入口 | 理由 |
| --- | --- |
| `sofel_font::FaceData::new`（`face_data.rs:72`） | 形式を判別する共通の入口で、1 回目の Type 1 と 2 回目の PCF の再現はこの経路を通った |
| `sofel_glyph_render::render_face`、`draw_face_outline`（`face.rs:64`、`:181`） | 共通フェイスの描画の入口 |
| `sofel_validate::validate`、`validate_with_limit`（`sofel-validate/src/lib.rs:22`、`:27`） | 2 回目の PCF の再現の経路 |
| `sofel_woff::encode`、sofel-vector、sofel-gpu の `encode` | 出力の側だが、入力のフォントを読む |

この中では、`FaceData::new` から `render_face` までを通す対象が、多くの形式を一つの対象で覆うので、効果が大きい見込みである（推測）。

### 3.6 差分 fuzzing

sofel は、FreeType と HarfBuzz との一致を多くの ADR で求めている。
`tools/ft-dump/ft-dump.c`（2590 行）と `tools/hb-dump/hb-dump.cc`（3913 行）は、輪郭、ヒント、ラスタ、COLR、シェーピング、サブセット、塗りを出力できる。
今は固定のフォントで比べる適合テスト（sofel-conformance）だけが使い、fuzz の対象からは使っていない。
fuzz の入力を両方に渡して比べると、panic や資源の枯渇のほかに、FreeType との食い違いも見つけられる。
ただし、FreeType と HarfBuzz を fuzz のビルドに組み込む必要があり、手間は大きい。
fontations の fauntlet は、渡したフォントを固定の大きさと位置で FreeType と比べるもので、fuzz の対象ではない（`fauntlet/README.md:8-9`）。

### 3.7 継続の実行

HarfBuzz は、プルリクエストごとに CIFuzz を 600 秒動かし（`.github/workflows/cifuzz.yml:3`、`:19-21`）、`test/fuzzing/fonts` を回帰テストとして流す（`test/fuzzing/meson.build:157-170`）。
fontations は OSS-Fuzz に任せ、リポジトリの CI に fuzz のジョブを持たない（`fuzz/README.md:3`）。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) は、週に二度、各対象を 600 秒動かし、コーパスを `actions/cache` で引き継ぐと決めている（`:73-77`）。
見つかった入力を回帰テストとして流すことは、[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) が、入口の crate の `tests/` に足すと決めている（`:78`）。
HarfBuzz のようにコーパスのディレクトリをそのまま回帰テストとして流す仕組みは、そのため足さなくてよい。

### 3.8 miri と sanitizer

`crates/*/src` の `unsafe` は、sofel-capi に 1035 か所あり、ほかは sofel-simd に 5 か所、sofel-outline に 4 か所だけである（`rg -c '\bunsafe\b' crates/*/src`）。
C の ABI は asan と tsan のテストで確かめている（`ci.yml:95-99`）が、miri の CI は無い。
2 回目の監査の未確認 1（`crates/sofel-capi/src/face.rs:43-66` の Box の移動と参照）は、miri で確かめられる種類の問題である。
[ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) は C の ABI の fuzz を対象から外した（`:88-90`）。
C の ABI には、fuzz よりも、既存のテストを miri で動かすジョブのほうが合う（推測）。

## 4. 優先度

監査の指摘の数、コードの量、`unsafe` の有無から、次の順を勧める。

1. 変更ごとと定期の実行に、`-timeout` と `-rss_limit_mb`（と `-malloc_limit_mb`）を置く。
   [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) の決定を変えるので、ADR が要る。
2. `target/testdata` と `crates/*/tests/data` のフォントを種として、変更ごとの実行にも渡す。
3. [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) の hint と type1 の対象を入れる。
   [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md) は、[ADR 0175](../adr/0175-bound-autohint-cmap-mappings.md) と [ADR 0176](../adr/0176-type1-charstring-limits.md) の実装の後と決めている。
   hint の対象は TrueType のヒントも呼ぶので、[ADR 0180](../adr/0180-truetype-loop-and-jump-limits.md) の実装の後にもする（この調査の提案）。
4. PCF、BDF、Type 1 の辞書を足す。
5. `FaceData::new` から `render_face` までを通す対象を足す。
6. sofel-capi のテストを miri で動かすジョブを足す。
7. FreeType と HarfBuzz との差分 fuzzing を、手間を見積もってから決める。

主な crate のコードの量（`src` の `.rs` の行数）は、read 32,565、subset 30,405、shape 24,594、outline 20,527、font 15,299、capi 12,162、type1 8,830 である。
2 回の監査の高い指摘 3 件は、どれも outline（自動ヒンタ、Type 1、glyf の複合）にある。

## 未確認のまとめ

- freetype2-testing の各対象の呼び出しの範囲、上限、`*.options` の中身。
- HarfBuzz が OSS-Fuzz で `HB_*_MAX_*` を下げているか。
- 監査のほかの入力（TrueType のループの `iup-N60000`、Type 1 の入れ子）を、仮のヒントと Type 1 の対象で試すこと。
- `-malloc_limit_mb` の値ごとの、CFF の確保の見つかり方。
- PCF、BDF、Type 1、PFR、FNT の種が、HarfBuzz の fuzzing のフォントにどれだけあるか。
- CFF の確保が、`-rss_limit_mb` を下げると実際に見つかるか。

## 参考文献

- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)、[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- [docs/research/2026-12-08-font-attack-techniques.md](2026-12-08-font-attack-techniques.md)
- [ADR 0177](../adr/0177-fuzz-targets-for-untrusted-paths.md)
- HarfBuzz `4cbeba18e`: `test/fuzzing/`、`src/failing-alloc.c`、`.github/workflows/cifuzz.yml`
- fontations `e5e7f433`: `fuzz/`、`fauntlet/`
- freetype2-testing `db8ae87`: `fuzzing/settings/oss-fuzz/`、`fuzzing/corpora/`
- LLVM, libFuzzer – a library for coverage-guided fuzz testing: https://llvm.org/docs/LibFuzzer.html
