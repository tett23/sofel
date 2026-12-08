# ADR 0177: ヒンティング、カラー、ビットマップ、PostScript 系のフェイスに fuzz の対象を足し、定期の長い実行を設ける

Status: superseded-pending [{"part":"実装しないこと（libFuzzer の `-timeout` と `-rss_limit_mb`）","by":["docs/adr/0184-fuzz-limits-seeds-and-dictionaries.md"]},{"part":"実装すること（定期のワークフローの動かし方、`hint` を加える時期、初めのコーパスの取り込みの手順）","by":["docs/adr/0184-fuzz-limits-seeds-and-dictionaries.md"]}]

## 文脈

2026-12-08 のセキュリティの監査（[docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md) の指摘 3 と 7）は、信頼できないフォントが通る経路の多くに fuzz の対象が無く、CI の fuzz が短いことを見つけた。
同じ監査の高の指摘二つ（自動ヒンタの cmap と、Type 1 の charstring）は、どちらも fuzz の届かない経路にあった。

この ADR は、fuzz の届かない主な経路に対象を足し、変更ごとの短い実行に加えて、週に二度の長い実行を設けることを決める。
以下、`fuzz/fuzz_targets/` の一つのファイルと、それが呼ぶ `fuzz/src/lib.rs` の関数の組を「対象」と呼ぶ。

## 調査した事項

調べたのは、ブランチ `codex/research-font-attacks`（`8341aa08`）である。
このブランチの `fuzz/` と `.github/` は、main の `e078adc8` と同じである。

### 今の対象と CI

- 対象は25個で、どれも `fuzz/src/lib.rs` の `check_*` を一つ呼ぶ（`fuzz/fuzz_targets/*.rs`、`fuzz/Cargo.toml` の `[[bin]]`）。
  表の読み取りと検証器、ファイル全体、glyf と CFF の輪郭、シェーピング、部分集合、再配置、Type 1 と BDF などの検証器、コンテナの展開を受け持つ。
- 輪郭の対象 `check_outline` は、最大256グリフを、ヒント無しで原寸と 16 px で描き、ラスタライズする（`fuzz/src/lib.rs:562-598`）。
  ヒンティングはしない。
- `fuzz/Cargo.toml` は `sofel-color` に依存するが、`fuzz/src/lib.rs` は使っていない。
  `sofel-bitmap`、`sofel-png`、`sofel-svg`、`sofel-glyph-render` には依存していない（`fuzz/Cargo.toml:13-24`）。
- CI の fuzz のジョブは、変更ごと（文書だけの変更を除く）に、25個の対象を別々の runner で60秒ずつ動かす（`.github/workflows/ci.yml:520-538`、`-max_total_time=60 -max_len=20000`）。
  コーパスを保存も取得もせず、定期の実行も無い（`.github/workflows/*.yml` に `schedule` が無い）。
- 追跡しているコーパスは13ファイルである（`git ls-files fuzz/corpus`）。
- 手元には nightly のツールチェーンと cargo-fuzz 0.13.2 がある。
- `docs/readme.ja.md:455` のファジングの対象の一覧は15個で、今の25個と合っていない。
- `docs/roadmap.md:44` に、手元で fuzz の対象の起動とコーパスの読み込みを確かめる項目がある。

### 対象の無い経路と、その入口

| 経路 | 入口 |
| --- | --- |
| TrueType のヒントの命令 | `sofel_outline::Outlines::load_truetype_v40`（`crates/sofel-outline/src/lib.rs:761`）、`load_truetype_v35`（`:738`）、`load_truetype_mono`（`:727`） |
| 自動ヒンタ | `Outlines::load_auto_hinted`（`lib.rs:901`）、`AutoHintCache::new`（`autofit/mod.rs:324`） |
| CFF のヒント付きの読み込み | `Outlines::load_with_hint`（`lib.rs:785`）、`load_bare_cff_hinted`（`:479`） |
| Type 1 と CID | `sofel_type1::face::Type1Face::new`（`crates/sofel-type1/src/face.rs:141`）、`sofel_outline::draw_type1`（`crates/sofel-outline/src/type1.rs:64`）、`draw_type1_native`（`:104`）、`sofel_outline::draw_cid`（`type1_cid.rs:96`）、`draw_cid_native`（`:122`） |
| Type 42 | `sofel_font::type42::Type42Face::new`（`crates/sofel-font/src/type42.rs:17`） |
| PFR | `sofel_outline::draw_pfr`（`crates/sofel-outline/src/pfr.rs:64`） |
| BDF、PCF、FNT のフェイス | `sofel_font::BitmapFormat::open`（`crates/sofel-font/src/bitmap_face.rs:41`） |
| COLR v0 と v1 | `sofel_color::paint`（`crates/sofel-color/src/lib.rs:118`）、`paint_recording`（`:130`）、`layers`（`:178`） |
| sbix、CBDT、EBDT | `sofel_bitmap::strikes`（`crates/sofel-bitmap/src/lib.rs:324`）、`glyph_bitmap`（`:402`） |
| PNG | `sofel_png::decode`（`crates/sofel-png/src/lib.rs:48`） |
| SVG | `sofel_svg::document`（`crates/sofel-svg/src/lib.rs:25`）、`parse_shapes`（`:258`） |
| グリフの描画 | `sofel_glyph_render::render`（`crates/sofel-glyph-render/src/lib.rs:113`） |
| ストローク | `sofel_outline::StrokeStyle::stroke`（`crates/sofel-outline/src/stroke.rs:70`） |

### ADR

- [ADR 0007](0007-sfnt-read-foundation.md) は、`fuzz/` をワークスペースの外に置き、cargo-fuzz で対象を作り、CI で nightly で各対象を60秒動かし、見つかった入力を `crates/sofel-read/tests/` の単体テストに足すと決めた（`:93-96`）。
- 各表や機能の ADR が、それぞれの対象を足してきた（[ADR 0011](0011-glyf-outlines.md)、[ADR 0020](0020-shaping-foundation.md)、[ADR 0021](0021-cff-outlines.md)、[ADR 0022](0022-subsetting.md)、[ADR 0096](0096-type1-bitmapfont-validators-and-allocation.md)、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) など）。
- [ADR 0033](0033-ci-latency-and-ligature-iteration.md) は、fuzz の時間の短縮をその ADR の範囲外とした（`:82`）。

## 実装すること

- 次の八つの対象を足す。
  どれも、任意のバイト列からフェイスかデータを作り、下の入口を呼び、panic しないことを確かめる。
  - `hint`：sfnt のフォントの先頭の256グリフを、TrueType の v40、v35、mono、自動ヒンタ、CFF のヒント付きで、12 px と 16 px で読む。
  - `type1`：PFA、PFB、CID、Type 42 のフェイスを開き、先頭の256グリフを、ヒント無しとネイティブのヒンタで読む。
  - `pfr`：PFR のフェイスの先頭の256グリフを描く。
  - `bitmap_face`：BDF、PCF、FNT のフェイスを開き、先頭の256グリフのビットマップを取り出す。
  - `color`：sfnt のフォントの先頭の256グリフの COLR の層を `layers` で取り出し、塗りを `sofel_color::paint_recording` で `Recording` に描く。
  - `bitmap`：sfnt のフォントの sbix、CBDT、EBDT のストライクと、先頭の256グリフのビットマップを取り出す。
  - `png`：任意のバイト列を、`max_pixels` を `1 << 24` として PNG として復号する。
  - `svg`：任意のバイト列を、展開の上限を `1 << 24` バイトとして SVG の文書として読み、図形を取り出す。
  上限の二つの値は、展開した結果が libFuzzer の既定の `-rss_limit_mb`（2048 MB）より十分小さくなるように選んだ。
- 足す対象が呼ぶ crate を、`fuzz/Cargo.toml` の依存に足す。
- 既存の `outline` の対象に、ストロークと `sofel_glyph_render::render` の呼び出しを足す。
- CI の変更ごとの fuzz のジョブの行列に、足した対象を加える（各60秒は変えない）。
- 新しいワークフロー `.github/workflows/fuzz-scheduled.yml` を足し、週に二度の `schedule` と `workflow_dispatch` で起動して、すべての対象を各600秒動かす。
  - 版の固定は [ADR 0178](0178-pin-ci-tools-and-ignore-agent-files.md) に従う。
  - コーパスは、対象ごとに `actions/cache` で、キー `fuzz-corpus-<対象>-<run_id>` で保存し、`restore-keys: fuzz-corpus-<対象>-` で前の実行のものを取得する。
  - 週に二度にするのは、GitHub が7日使われないキャッシュを消すためである（GitHub の仕様で、リポジトリの中では確かめていない）。
  - 見つかった入力は、ワークフローの成果物（artifact）として残す。
- 見つかった入力は、[ADR 0007](0007-sfnt-read-foundation.md) にならい、その入力が通った入口の crate の `tests/` に単体テストの入力として足してから直す。
- 足す対象のうち `hint` と `type1` は、[ADR 0175](0175-bound-autohint-cmap-mappings.md) と [ADR 0176](0176-type1-charstring-limits.md) の実装の後に、変更ごとの行列と定期のワークフローの両方に加える。
  その前に加えると、二つの ADR が直す既知の問題で CI が落ちるためである。
  加えるのは、二つの ADR のうち後に実装するほうのプルリクエストとし、そこで A3 と A4 をもう一度確かめる。
- `docs/readme.ja.md` のファジングの節の対象の一覧を今の対象に直し、`target/testdata` のフォントを初めのコーパスに取り込む手順を書く（コーパスはリポジトリに足さない）。
- `docs/specifications/verification.md` の「正しさの検査」に、変更ごとの実行と定期の実行を書く。
- 取り込みの手順で `docs/roadmap.md:44` の項目を満たすので、実装の後に `roadmap` スキルの手順でその項目を消す。

## 実装しないこと

- C の ABI（`sofel-capi`）の fuzz の対象。
  C の ABI は、ポインタと長さの契約を呼び出し側が守る前提で、その契約の外の入力は fuzz で意味のある入力にならない。
  C の ABI は、今の asan と tsan のテスト（`.github/workflows/ci.yml:96-100`）で守る。
- OSS-Fuzz への登録。
- 変更ごとの fuzz の時間を延ばすこと。
- libFuzzer の `-timeout` と `-rss_limit_mb` の値を変えること。
  既定の値のままとし、超えた入力は既定のとおり失敗として報告される。

## 不変条件

なし。
この ADR は、テストの仕組みと CI の手順を決めるもので、ライブラリの振る舞いを変えない。
足す対象が確かめる性質（panic しないこと）は、各入口の既存の決まりである。

## 受けいれ条件

- A1: 足した八つの対象と、広げた `outline` の対象が、`cargo +nightly fuzz build` でビルドできる。
- A2: 各対象を手元で60秒ずつ動かし、panic が無いことを確かめる。
  `hint` と `type1` は、[ADR 0175](0175-bound-autohint-cmap-mappings.md) と [ADR 0176](0176-type1-charstring-limits.md) の実装の後に確かめる。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
- A3: 変更ごとの CI の fuzz のジョブが、足した対象を含めて通る。
  [ADR 0175](0175-bound-autohint-cmap-mappings.md) と [ADR 0176](0176-type1-charstring-limits.md) の実装の前は、`hint` と `type1` を除く。
- A4: マージの後に、定期のワークフローを `workflow_dispatch` で二回続けて動かし、どちらの実行でも対象がすべて通り、二回目の実行が一回目のコーパスを取得することを確かめる。
  対象の範囲は A3 と同じである。
  手で確かめ、実行の URL を実装のプルリクエストのコメントに書く。

## テスト設計

- A1 と A3 は CI で確かめる。
- A2 は、`cargo +nightly fuzz run <対象> -- -max_total_time=60 -max_len=20000` を対象ごとに動かして確かめる。
- A4 は、マージの後に `gh workflow run fuzz-scheduled.yml` を二回続けて動かし、二回目のログで `actions/cache` の取得が当たったことを見る。

## トレードオフ

- 変更ごとの CI の runner が8個増える。
  各60秒と、nightly と cargo-fuzz の導入とビルドの時間が加わる。
- 定期の実行は、変更ごとの実行より深い経路に届くが、見つかるのは変更から数日後になる。
- C の ABI を fuzz の対象から外すので、C の ABI の `unsafe` は、引き続き asan と tsan のテストと読みで守る。

## 参考文献

- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)
- [docs/research/2026-12-08-font-attack-techniques.md](../research/2026-12-08-font-attack-techniques.md)
- [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)、[libFuzzer](https://llvm.org/docs/LibFuzzer.html)
- [ADR 0007](0007-sfnt-read-foundation.md)、[ADR 0033](0033-ci-latency-and-ligature-iteration.md)、[ADR 0175](0175-bound-autohint-cmap-mappings.md)、[ADR 0176](0176-type1-charstring-limits.md)、[ADR 0178](0178-pin-ci-tools-and-ignore-agent-files.md)
