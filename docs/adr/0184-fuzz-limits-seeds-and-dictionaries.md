# ADR 0184: fuzz に資源の上限と辞書を置き、定期の実行に種の入力を渡し、共通のフェイスの対象を足す

Status: superseded [{"part":"実行のスクリプト（`-rss_limit_mb=512`）とトレードオフ（`-rss_limit_mb=512` の項）","by":["docs/adr/0186-fuzz-default-rss-limit-and-per-change-artifacts.md"]}]

## 文脈

2026-12-08 の 2 回のセキュリティの監査（[1 回目](../audits/2026-12-08-security-audit.md)、[2 回目](../audits/2026-12-08-security-audit-2.md)）が見つけた資源の枯渇と panic は、どれも fuzz が見つけていなかった。
[docs/research/2026-12-08-fuzzing-opportunities.md](../research/2026-12-08-fuzzing-opportunities.md)（以下「調査」）は、その原因を調べた。
入口に届かなかった指摘は、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) が足す対象で覆う。
一方で、入口に届いていたのに見つけられなかった指摘の原因は、libFuzzer の上限が大きいこと、種の入力と辞書が無いことだった。

[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) は、libFuzzer の `-timeout` と `-rss_limit_mb` を既定のままにすると決めた（`:93-94`）。
この ADR は、資源の上限を置き、辞書を足し、定期の実行に種の入力を渡し、多くの形式を一つで覆う対象を足すことを決める。
そのため、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の次の部分を変える。

- `-timeout` と `-rss_limit_mb` を既定のままにすること（`:93-94`）。
- 定期のワークフローの動かし方（`:73`）。`fuzz/run.sh` で、種の入力を渡して動かす。
- `hint` を CI に加える時期（`:79-81`）。[ADR 0180](0180-truetype-loop-and-jump-limits.md) の実装の後にもする。`type1` の時期は変えない。
- `target/testdata` のフォントを初めのコーパスに取り込む手順（`:82`）。`fuzz/run.sh --seeds` の使い方に置き換える。

この ADR の言葉は次のとおりである。

- 対象：[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) と同じく、`fuzz/fuzz_targets/` の一つのファイルと、それが呼ぶ `fuzz/src/` の関数の組。
- 種の入力：libFuzzer が変異の元にする初めの入力の集まり（seed corpus）。
- 全体のファイルの対象：入力のバイト列を、前置きを付けずに一つのフォントのファイルとして読む対象。

## 調査した事項

調べたのは、ブランチ `adr/security-audit-2-findings` の `9398ae01`（main の `dbcd2f31` を取り込んだもの）である。

### 今の CI と対象

- 変更ごとの fuzz のジョブは、25 個の対象を `cargo +"$NIGHTLY" fuzz run <対象> -- -max_total_time=60 -max_len=20000` で動かす（`.github/workflows/ci.yml:524-545`）。
  `-timeout`、`-rss_limit_mb`、`-malloc_limit_mb`、`-dict` は渡していない。
- 辞書のファイルは無い（`fd -e dict . fuzz` の結果が空）。
- cargo-fuzz 0.13.2 の `fuzz run` は、コーパスのディレクトリを一つでも引数に渡すと、既定の `fuzz/corpus/<対象>` を渡さない（`cargo-fuzz-0.13.2/src/project.rs:519-525`）。
  libFuzzer は、新しい入力を一つめのディレクトリに書く（libFuzzer の文書）。
- 全体のファイルの対象は、`font`（`fuzz/src/lib.rs:100`）、`outline`（`:562`）、`type1_validators`（`:1713`）、`bitmap_validators`（`:1747`）である。
  ほかの対象は、入力の先頭に数バイトの前置きを読むか（`cmap` の `:30-31`、`subset` の `:1502-1505` など）、表一つを読む。
- `sofel_font::FaceData::new`（`crates/sofel-font/src/face_data.rs:72`）は、sfnt、Type 1、Type 42 などの展開済みのフォントを読む共通の入口である。
  `FaceData::face_count`（`:96`）と `open`（`:142`）で面を開き、`as_face`（`:224`）で `Face` を得る。
  `sofel_glyph_render::render_face`（`crates/sofel-glyph-render/src/face.rs:64`）と `draw_face_outline`（`:181`）は、その `Face` のグリフを描く。
  fuzz の対象は、この入口を呼んでいない（`rg -n 'FaceData|render_face' fuzz/src` の結果が空）。

### 実験

実験は、2026-12-08 に、macOS（aarch64）で、cargo-fuzz の既定のビルド（AddressSanitizer あり）で行った。
対象は、main の `589b9ed6` の `fuzz/` を写してビルドしたものである。
コマンドと出力は、調査の 2 節に記録した。

- `outline` に複合グリフの鎖（深さ 16）を種として渡すと、今の CI の設定では一つの入力に 14 秒かかって終了コード 0 で終わり、`-timeout=10` を足すと `libFuzzer: timeout` で失敗した。
- `outline` に、`target/testdata/harfbuzz/test` の `fuzzing/fonts`、`api/fonts`、`shape/data/in-house/fonts`、`subset/data/fonts` の 1143 のファイル（うち一つは空で、libFuzzer の表示は `files: 1142`）を種として渡し、`-runs=0 -max_len=20000 -timeout=10` で種だけを流した。
  - `-rss_limit_mb=512 -malloc_limit_mb=512` でも `-rss_limit_mb=256 -malloc_limit_mb=256` でも、失敗は無かった。
  - 種を流し終えたときの RSS は 104 MB、カバレッジは `cov: 7142 ft: 24724` だった。
  - 種を流すだけで、512 MB の組では 46 秒、256 MB の組では 93 秒かかった。
  - 1143 のファイルのうち 208 は 20000 バイトを超え、`-max_len=20000` で切られて読まれる。
- 同じ種を `location` に渡すと、`cov: 52` にとどまった。
  `location` は入力の先頭を軸の座標として読むので（`fuzz/src/location.rs:8-14`）、フォントのファイルをそのまま種にしても深い経路に届かない。
- 種のファイルのうち、`fuzzing/fonts` の 532 のファイルの多くは拡張子を持たない（`.ttf` と `.otf` は 23）。
- ビットマップのフォントの試験用のファイルは `crates/sofel-bitmapfont/tests/data` に 12 個ある（BDF、PCF、FNT、FON）。
  Type 1 と CID の試験用のファイルは、`crates/sofel-type1/tests` に無い（テストの中でバイト列を作っている）。

### 上流

- freetype2-testing（`db8ae87`）は、`fuzzing/settings/oss-fuzz/bdf.dict` と `type1.dict` を持つ。
- HarfBuzz（`4cbeba18e`）と fontations（`e5e7f433`）は辞書を持たない。

### ADR

- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) は、`hint`、`type1`、`pfr`、`bitmap_face`、`color`、`bitmap`、`png`、`svg` の対象と、週に二度の定期のワークフロー `fuzz-scheduled.yml` を足すと決めた（`:59-77`）。
  `hint` と `type1` は、[ADR 0175](0175-bound-autohint-cmap-mappings.md) と [ADR 0176](0176-type1-charstring-limits.md) の実装の後に CI に加えると決めた（`:79-81`）。
  [ADR 0176](0176-type1-charstring-limits.md) は実装を終え、[ADR 0175](0175-bound-autohint-cmap-mappings.md) はまだである（ステータスの行）。
- [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)、[ADR 0180](0180-truetype-loop-and-jump-limits.md)、[ADR 0181](0181-bound-ot-svg-documents.md)、[ADR 0182](0182-pcf-sizes-like-freetype.md) は、2 回目の監査の指摘を直すと決めたが、まだ実装していない。

## 実装すること

### 実行のスクリプト

- `fuzz/run.sh` を足す。
  形は `fuzz/run.sh [--seeds] <対象> <秒>` である。
  POSIX の sh で書き、`fuzz/` から次を実行する。
  実行の前に `mkdir -p corpus/<対象>` をする。

  ```sh
  cargo +"$(cat nightly.txt)" fuzz run <対象> corpus/<対象> [種のディレクトリ…] -- \
    -max_total_time=<秒> -max_len=20000 \
    -timeout=10 -rss_limit_mb=512 -malloc_limit_mb=256 [-dict=<辞書>]
  ```

- 変更ごとの CI の fuzz のジョブと、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の定期のワークフローは、どちらもこのスクリプトで対象を動かす。
  手元で動かすときも、このスクリプトを使う。
- 上限の値は次のとおりとし、すべての対象で同じにする。
  - `-timeout=10`：一つの入力に 10 秒を超えたら失敗にする。調査の実験では、複合グリフの鎖をこの値で失敗にできた。
  - `-rss_limit_mb=512`：常駐の大きさが 512 MB を超えたら失敗にする。種を流した `outline` の RSS は 104 MB だった。
  - `-malloc_limit_mb=256`：一回の確保が 256 MB を超えたら失敗にする。2 回の監査の 2 GiB から 4 GiB の確保は、この値で失敗になる。
  - [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `png` の `max_pixels`（`1 << 24`）は RGBA で 64 MiB、`svg` の展開の上限は 16 MiB なので、二つの上限の値の中に収まる（[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `:69` の前提は、この値でも成り立つ）。
- コーパスの一つめの引数は、いつも `corpus/<対象>` とする。
  cargo-fuzz は、コーパスの引数を渡すと既定のディレクトリを足さないので、スクリプトが明示して渡す。
  libFuzzer は新しい入力をこの一つめのディレクトリに書くので、種のディレクトリには書かない。
- `--seeds` を付けたときは、次の表の対象に、表の種のディレクトリを二つめ以降の引数として渡す。
  ディレクトリは、拡張子で絞らずにそのまま渡す。
  表のパスはリポジトリのルートからのもので、`fuzz/` からは前に `../` を付けて渡す。

  | 対象 | 種のディレクトリ（リポジトリのルートから） |
  | --- | --- |
  | `font`、`outline`、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `hint`、`color`、`bitmap` | `target/testdata/harfbuzz/test/fuzzing/fonts`、`target/testdata/harfbuzz/test/api/fonts`、`target/testdata/harfbuzz/test/shape/data/in-house/fonts`、`target/testdata/harfbuzz/test/subset/data/fonts` |
  | `bitmap_validators`、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `bitmap_face` | `crates/sofel-bitmapfont/tests/data` |
  | `face`（下で足す） | 上の二つの行のすべて |

  ほかの対象には、`--seeds` を付けても種のディレクトリを渡さない。
  `type1_validators` と [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `type1` は全体のファイルの対象だが、Type 1 と CID の試験用のファイルがリポジトリに無いので、表に入れない。
  種のディレクトリが無いときは、スクリプトは誤りで終わる。

### 辞書

- `fuzz/dict/` に、libFuzzer の辞書の形式で三つの辞書を足す。
  - `sfnt.dict`：sfnt の表のタグ（少なくとも `head`、`hhea`、`maxp`、`loca`、`glyf`、`CFF `、`CFF2`、`cmap`、`hmtx`、`name`、`OS/2`、`post`、`fpgm`、`prep`、`cvt `、`gasp`、`COLR`、`CPAL`、`SVG `、`CBDT`、`CBLC`、`sbix`、`EBDT`、`EBLC`、`GSUB`、`GPOS`、`GDEF`、`fvar`、`gvar`、`avar`、`HVAR`）と、sfnt の版の値（`\x00\x01\x00\x00`、`OTTO`、`true`、`ttcf`）。
  - `bitmap.dict`：BDF の鍵（少なくとも `STARTFONT`、`SIZE`、`FONTBOUNDINGBOX`、`STARTPROPERTIES`、`ENDPROPERTIES`、`CHARS`、`STARTCHAR`、`ENCODING`、`BBX`、`BITMAP`、`ENDCHAR`、`ENDFONT`）と、PCF と BDF の性質の名前（少なくとも `POINT_SIZE`、`PIXEL_SIZE`、`RESOLUTION_X`、`RESOLUTION_Y`、`AVERAGE_WIDTH`、`FONT_ASCENT`、`FONT_DESCENT`）と、PCF の頭（`\x01fcp`）と、大きな 4 バイトの値（`\x7f\xff\xff\xff`、`\xff\xff\xff\xff`）。
  - `type1.dict`：Type 1 と CID の鍵と演算子（少なくとも `%!PS-AdobeFont`、`%!FontType1`、`/Subrs`、`/CharStrings`、`/Private`、`/FontMatrix`、`/Encoding`、`eexec`、`RD`、`ND`、`NP`、`/CIDFontType`、`StartData`）。
  上流の freetype2-testing の `bdf.dict` と `type1.dict` は、ライセンスを確かめてから中身を取り込んでよい。
- `fuzz/run.sh` は、対象ごとに次の辞書を `-dict` で渡す。
  `--seeds` の有無によらず渡す。
  - `bitmap_validators`、`bitmap_face`：`bitmap.dict`
  - `type1_validators`、`type1`：`type1.dict`
  - `container`、`deserialize`、`repack`、`png`、`svg`、`pfr`：辞書を渡さない
  - `face` と、ほかのすべての対象：`sfnt.dict`

  libFuzzer は `-dict` を一つしか受けないので、対象ごとに一つを選ぶ。
  `face` は Type 1 とビットマップのフォントも開くが、種の多くが sfnt なので `sfnt.dict` とする。
  `container` は WOFF の表の目録も読むが、gzip、LZW、bzip2 の入力が多いので辞書を渡さない。
  `pfr` は sfnt ではないので辞書を渡さない。

### 共通のフェイスの対象

- 対象 `face` を足す。
  入力のバイト列を `FaceData::new` で読み、`face_count` の面のうち先頭の 4 面を `open` で開く。
  各面の `as_face` の `Face` について、先頭の 256 グリフを、`render_face` で 16 ppem で描き（`strike` は `None`）、`draw_face_outline` で 16 ppem の輪郭を取り出す。
  誤りは無視し、panic と資源の上限の超過だけを失敗とする。
- `face` を `fuzz/Cargo.toml` の `[[bin]]` に足し、`sofel-glyph-render` を依存に足す。

### CI と定期の実行

- 変更ごとの CI の fuzz のジョブは、`fuzz/run.sh <対象> 60` で動かす。
  種の入力は渡さない。
  調査の実験で、種を流すだけで 60 秒の大半を使ったためである。
- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の定期のワークフローは、`fuzz/run.sh --seeds <対象> 600` で動かす。
  種の入力のために、`ci.yml` と同じ `actions/cache` のキーで `target/testdata` を取得し、`sh scripts/fetch-testdata.sh` を実行する。
- `face` は、変更ごとの行列と定期のワークフローの両方に加える。
- この ADR の実装は、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)、[ADR 0181](0181-bound-ot-svg-documents.md)、[ADR 0182](0182-pcf-sizes-like-freetype.md) の実装の後に行う。
  [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) は、この ADR が動かす対象と定期のワークフローを足す。
  ほかの三つは、上限と辞書と `face` の下で CI が落ちうる既知の問題（複合グリフの鎖、OT-SVG の展開、PCF の大きさのあふれ）を直す。
  このうち CI を落とすと確かめたのは複合グリフの鎖だけで、ほかの二つは推測である。
  既知の問題を CI の失敗として抱えないために、三つの後とする。
- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `hint` の対象は、[ADR 0175](0175-bound-autohint-cmap-mappings.md) と [ADR 0176](0176-type1-charstring-limits.md) に加えて、[ADR 0180](0180-truetype-loop-and-jump-limits.md) の実装の後に CI に加える。
  `hint` は TrueType のヒントを動かすので、[ADR 0180](0180-truetype-loop-and-jump-limits.md) が直す LOOPCALL と負の跳びの問題が、この ADR の `-timeout` で失敗になるためである。

### 文書

- `docs/readme.ja.md` のファジングの節に、`fuzz/run.sh` の使い方と、`--seeds` の前に `sh scripts/fetch-testdata.sh` が要ることを書く。
- `docs/specifications/verification.md` の「正しさの検査」に、上限の値、辞書、変更ごとと定期の実行の違いを書く。

## 実装しないこと

- 前置きを読む対象（`cmap`、`location`、`shape`、`subset` など）への種の入力。
  フォントのファイルをそのまま渡しても深い経路に届かないことを、`location` の実験で確かめた。
  前置きを付けた種を作る仕組みは、要るときに別の ADR で決める。
- 変更ごとの実行への種の入力。
  実験で、`outline` の種を流すだけで 46 秒から 93 秒かかった。
- `-max_len` を変えること。
- `arbitrary` で sfnt を組み立てる構造を意識した対象、FreeType と HarfBuzz との差分 fuzzing、確保を数えるアロケータで不変条件の予算を assert すること。
  調査の 3.4、3.6、3.1 節の提案で、手間が大きいので、この ADR の後に別の ADR で決める。
- sofel-capi のテストを miri で動かすこと。
  fuzz とは別の仕組みなので、別の ADR で決める。
- OSS-Fuzz への登録（[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) のとおり）。

## 不変条件

なし。
この ADR は、テストの仕組みと CI の手順を決めるもので、ライブラリの振る舞いを変えない。
`face` の対象が確かめる性質（panic しないこと）は、各入口の既存の決まりである。

## 受けいれ条件

- A1: `face` を含むすべての対象が、`cargo +"$(cat nightly.txt)" fuzz build` でビルドできる。
- A2: `fuzz/run.sh <対象> 60` を、すべての対象で動かし、失敗が無いことを確かめる。
  [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の `hint` と `type1` が入る前は、その二つを除く。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
- A3: `fuzz/run.sh --seeds outline 60` と `fuzz/run.sh --seeds face 60` が種のディレクトリを読み、失敗が無いことを確かめる。
  種を読んだことは、libFuzzer の `INFO: seed corpus: files:` の行の値が 1142 以上であることで見る。
  手で確かめ、ログの該当の行を実装のプルリクエストに書く。
- A4: `fuzz/run.sh` の上限が効くことを、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の実装の前のコミットで確かめる。
  2 回目の監査の `comp-D16-K2` と同じ形の鎖（グリフ i がグリフ i+1 を 2 回参照する、深さ 16 の複合グリフ）を作って `fuzz/corpus/outline/` に置き、`fuzz/run.sh outline 60` が `libFuzzer: timeout` で失敗することを見る。
  手で確かめ、ログの該当の行を実装のプルリクエストに書く。
- A5: 変更ごとの CI の fuzz のジョブが、`fuzz/run.sh` で動いて通る。
- A6: マージの後に、定期のワークフローを `workflow_dispatch` で動かし、すべての対象が通ることを確かめる。
  種の表の対象では、ログの `INFO: seed corpus: files:` の値が、その対象の種のディレクトリのファイルの数から空のファイルを除いた数以上であることも見る。
  手で確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- A1 と A5 は CI で確かめる。
- A2、A3、A4 は、手元で `fuzz/run.sh` を動かして確かめる。
  A4 は、`git worktree add` で [ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の実装の前のコミットを取り出し、そこに `fuzz/run.sh` を写して動かす。
  鎖のフォントは、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) のテスト `adr0179_i3_i5_chains_stop_within_budget` が作る入力と同じ作り方で作る。
- A6 は、`gh workflow run fuzz-scheduled.yml` の後に `gh run view --log` で確かめる。

## トレードオフ

- 上限を下げると、正しいが重い入力も失敗として報告されうる。
  実験では、`outline` の種のどれも上限に掛からなかったが、ほかの対象は確かめていない（A2 と A6 で確かめる）。
- 種のファイルのうち 20000 バイトを超えるもの（実験の 1143 のうち 208）は、`-max_len=20000` で切られるので、末尾にある表に届かない。
- `-rss_limit_mb=512` は、2 回目の監査の CFF の確保のピーク（344 MB）を失敗にしない。
  AddressSanitizer の下の常駐の大きさは、種を流しただけで 104 MB あり、256 MB まで下げると正しい入力との差が小さいためである。
  CFF の確保は、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) の I5 の境界のテストで守る。
- 変更ごとの実行には種を渡さないので、深い経路は定期の実行でしか探らない。
  見つかるのは、変更から数日後になる。
- 種の入力は、`testdata.lock` で固定した上流のファイルなので、上流の版を上げると種も変わる。
- 辞書の語は、この ADR に書いたものより多くてよい。
  語を足すことは、この ADR の範囲の中の変更とする。

## 参考文献

- [docs/research/2026-12-08-fuzzing-opportunities.md](../research/2026-12-08-fuzzing-opportunities.md)
- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)、[docs/audits/2026-12-08-security-audit-2.md](../audits/2026-12-08-security-audit-2.md)
- [ADR 0175](0175-bound-autohint-cmap-mappings.md)、[ADR 0176](0176-type1-charstring-limits.md)、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md)、[ADR 0180](0180-truetype-loop-and-jump-limits.md)、[ADR 0181](0181-bound-ot-svg-documents.md)、[ADR 0182](0182-pcf-sizes-like-freetype.md)
- cargo-fuzz 0.13.2: `src/project.rs`
- LLVM, libFuzzer – a library for coverage-guided fuzz testing: https://llvm.org/docs/LibFuzzer.html（`-timeout`、`-rss_limit_mb`、`-malloc_limit_mb`、`-dict`）
- freetype2-testing `db8ae87`: `fuzzing/settings/oss-fuzz/bdf.dict`、`type1.dict`
