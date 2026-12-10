# ADR 0203: fuzz の届かない入口に対象を足す

Status: accepted-pending

## 文脈

sofel の fuzz は、`fuzz/fuzz_targets/` の対象から `fuzz/src/lib.rs` の `check_<名前>` を呼ぶ形で、32 個の対象を変更ごとの CI と定期の実行で動かしている ([ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)、[ADR 0186](0186-fuzz-default-rss-limit-and-per-change-artifacts.md))。
ところが、外から来るバイト列や文字列を受ける公開の関数のうち、fuzz の対象から直接は呼ばれないものが残っている。
とくに、`sofel_validate::validate` は、コンテナの展開から全形式の検証までを一度に通す入口だが、fuzz で動いていない。

この ADR は、直接は呼ばれない入口に、対象を足すか、今の対象を広げる。
HarfBuzz との差分 fuzz は [ADR 0205](0205-differential-fuzz-against-harfbuzz.md) で、書いて読む往復の検査は [ADR 0206](0206-fuzz-round-trip-checks.md) で決める。

## 調査した事項

コードは、コミット a2a904f9 (origin/main) で読んだ。

### 今の対象と実行

- `fuzz/Cargo.toml` の `[[bin]]` は 34 個である (`rg -c '^\[\[bin\]\]' fuzz/Cargo.toml`)。
- 変更ごとの CI ([`.github/workflows/ci.yml:566`](../../.github/workflows/ci.yml)) と定期の実行 ([`.github/workflows/fuzz-scheduled.yml:31`](../../.github/workflows/fuzz-scheduled.yml)) の行列は、同じ 32 個の対象である。
  残りの `hint` と `type1` は、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の未実装の分で、行列に入っていない。
- [`fuzz/run.sh:37-43`](../../fuzz/run.sh) は、対象の名前で辞書を選ぶ。
  `type1_validators` と `type1` は `dict/type1.dict`、`container`、`deserialize`、`repack`、`png`、`svg`、`pfr` は辞書なし、ほかは `dict/sfnt.dict` である。
- [`fuzz/run.sh:77-79`](../../fuzz/run.sh) は、どの対象も `-max_len=20000 -timeout=10 -rss_limit_mb=2048 -malloc_limit_mb=256` で動かす。
- 仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) は、辞書の表 (35-40 行) と種のディレクトリの表 (46-50 行) を持つ。
  [`docs/readme.ja.md`](../readme.ja.md) の 466-480 行は、対象の数 (34 個) と一覧、種を読む対象を書く。

### 直接は呼ばれない入口

`fuzz/src/lib.rs` と `crates/` を `rg` で探し、次の公開の関数が `fuzz/src/lib.rs` から直接は呼ばれないことを確かめた。

| 入口 | 場所 | 受けるもの |
| --- | --- | --- |
| `sofel_validate::validate`、`validate_with_limit` | [`crates/sofel-validate/src/lib.rs:22,27`](../../crates/sofel-validate/src/lib.rs) | フォントのファイルのバイト列。`sofel_container::unwrap` で展開してから `validate_unwrapped` に渡す |
| `sofel_font::OpenedFace::attach_afm` | [`crates/sofel-font/src/face_data.rs:237`](../../crates/sofel-font/src/face_data.rs) | Type 1 のフェイスに付ける AFM のバイト列 |
| `sofel_font::OpenedFace::attach_pfm` | [`crates/sofel-font/src/face_data.rs:245`](../../crates/sofel-font/src/face_data.rs) | Type 1 のフェイスに付ける PFM のバイト列 |
| `sofel_font::var::gvar::apply_cvar_hb` | [`crates/sofel-font/src/var/gvar.rs:1142`](../../crates/sofel-font/src/var/gvar.rs) | `cvt ` と `cvar` のバイト列と軸の座標 |
| `sofel_png::decode_rgba` | [`crates/sofel-png/src/lib.rs:182`](../../crates/sofel-png/src/lib.rs) | PNG のバイト列 |
| `sofel_png::decode_for_paint` | [`crates/sofel-png/src/lib.rs:134`](../../crates/sofel-png/src/lib.rs) | PNG のバイト列 |
| `sofel_font::Variation::parse` | [`crates/sofel-font/src/var.rs:521`](../../crates/sofel-font/src/var.rs) | 軸の設定の文字列 |
| `sofel_subset::axis_range_from_string` | [`crates/sofel-subset/src/args.rs:240`](../../crates/sofel-subset/src/args.rs) | 軸の範囲の文字列 |
| `sofel_shape::Script::from_iso15924` | [`crates/sofel-unicode/src/lib.rs:165`](../../crates/sofel-unicode/src/lib.rs) (`sofel-shape` が公開し直す、[`crates/sofel-shape/src/lib.rs:78`](../../crates/sofel-shape/src/lib.rs)) | 4 バイトの用字系のタグ |
| `sofel_cli::variation_options::parse_variations`、`parse_named_instance` | [`crates/sofel-cli/src/variation_options.rs:6,14`](../../crates/sofel-cli/src/variation_options.rs) | コマンドラインの引数の文字列 |
| `sofel_cli::shape::parse_feature_list` | [`crates/sofel-cli/src/shape.rs:709`](../../crates/sofel-cli/src/shape.rs) | コマンドラインの引数のバイト列 |
| `sofel_cli::subset::parse_with` | [`crates/sofel-cli/src/subset.rs:454`](../../crates/sofel-cli/src/subset.rs) | コマンドラインの引数の列と、ファイルを読む関数 (`ReadFile`、[`subset.rs:414`](../../crates/sofel-cli/src/subset.rs)) |

このうち、ほかの経路から呼ばれるものは次のとおりである。

- `apply_cvar_hb` は、サブセット化のインスタンス化から、軸を既定でない位置に固定したときだけ呼ばれる ([`crates/sofel-subset/src/tables/mod.rs:288-294`](../../crates/sofel-subset/src/tables/mod.rs))。
  `check_subset` は、全軸を既定に固定するか、固定しないかの入力しか作らない ([`fuzz/src/lib.rs:1548-1552`](../../fuzz/src/lib.rs))。
  そのため、今の fuzz の対象からは呼ばれない。
- `decode_for_paint` と同じ処理の `decode_for_paint_into` は、カラーのラスタライズから呼ばれる ([`crates/sofel-glyph-render/src/colr_raster.rs:387`](../../crates/sofel-glyph-render/src/colr_raster.rs))。
  `color` や `face` の対象がこの経路を通るかは、確かめていない。
- `decode_rgba`、`attach_pfm`、`Variation::parse`、`axis_range_from_string`、`Script::from_iso15924` は、C の ABI から呼ばれる (`crates/sofel-capi/src/vector.rs:28`、`face.rs:57`、`variation.rs:940`、`subset.rs:662`、`shape.rs:128`)。
  C の ABI そのものは、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) が fuzz の対象から外している。

`sofel_inflate::zlib` は、`container` の対象から WOFF の展開を通して呼ばれる ([`crates/sofel-woff/src/decode.rs:163`](../../crates/sofel-woff/src/decode.rs))。
そのため、表に入れない。

### fuzz の crate の依存

`fuzz/Cargo.toml` は、`sofel-validate` と `sofel-cli` に依存していない。
`sofel-shape` には依存している。
`sofel-cli` は、`sofel-read`、`sofel-font`、`sofel-shape`、`sofel-validate` などの crate に依存する ([`crates/sofel-cli/Cargo.toml:10-29`](../../crates/sofel-cli/Cargo.toml))。

## 実装すること

### 足す対象

次の四つの対象を足し、`fuzz/src/lib.rs` に同じ名前の `check_<名前>` を置く。
どの対象も、エラーを無視し、panic しないことだけを確かめる。

| 対象 | 入力の読み方 | 呼ぶもの |
| --- | --- | --- |
| `validate` | 入力をそのままフォントのファイルとする | `sofel_validate::validate_with_limit(data, 1 << 24)` |
| `cvar` | 1 バイト目の値を 5 で割った余りを軸の数 n とし、次の 2n バイトを n 個の F2Dot14 の座標 (i16、ビッグエンディアン) とする。次の 2 バイトを `cvt ` の長さ L (u16) とし、次の L バイトを `cvt `、残りを `cvar` とする。足りなければ何もしない | `apply_cvar_hb(&mut cvt, cvar, &coords)` |
| `attach` | 1、2 バイト目をフォントの長さ N (u16) とし、次の N バイトをフォント、残りを付ける計量のデータとする。足りなければ何もしない | `FaceData::new(font)` と `open(0)` が成功したとき、`OpenedFace::attach_afm(rest)`。もう一度 `open(0)` で開いたフェイスに `OpenedFace::attach_pfm(rest)` |
| `text` | 入力を UTF-8 として読む。読めなければ、バイト列を受ける関数だけを呼ぶ | 下の「`text` の呼ぶもの」 |

`text` の対象は、次をすべて同じ入力で呼ぶ。

- 文字列として: `Variation::parse`、`axis_range_from_string`、`parse_variations`、`parse_named_instance`。
- 文字列として: 入力を NUL で区切った列を引数とし、ファイルを読む関数がいつもエラーを返す `parse_with`。
- バイト列として: `parse_feature_list`、`Script::from_iso15924`。

`cvar` の座標は、`apply_cvar_hb` が受ける `i32` の値に、i16 の値をそのまま広げて渡す。
`cvt ` の長さを入力から決めるのは、`cvt ` と `cvar` の長さの組を fuzz が変えられるようにするためである。

### 広げる対象

`check_png` は、今の `sofel_png::decode` に加えて、同じ入力と同じ上限 (`1 << 24`) で `decode_rgba` と `decode_for_paint` を呼ぶ。
入力の形を変えないので、今のコーパスをそのまま使える。

### 実行のスクリプトと CI

- `fuzz/Cargo.toml` に、四つの `[[bin]]` と、`sofel-validate` と `sofel-cli` への依存を足す。
  `Script` は、依存している `sofel-shape` から使う。
- `fuzz/run.sh` の辞書の選び方に、`attach` を `dict/type1.dict` に、`text` を辞書なしに足す。
  `validate` と `cvar` は、今の既定 (`dict/sfnt.dict`) のままにする。
- `fuzz/run.sh` の種の選び方で、`validate` は `face` と同じ種のディレクトリを使う。
  ほかの三つは、種を持たない。
- 変更ごとの CI と定期の実行の行列に、四つの対象を足す。

### 仕様書と README

- 仕様書の [`docs/specifications/verification.md`](../specifications/verification.md) の辞書の表に `attach` と `text` を、種のディレクトリの表に `validate` を足し、この ADR へのリンクを付ける。
- [`docs/readme.ja.md`](../readme.ja.md) の対象の数と一覧 (466-480 行) に四つの対象と `png` の広げた分と `validate` の種を書き、この ADR へのリンクを付ける。

## 実装しないこと

- `sofel_shape::glyph_from_string` の対象。
  グリフの名前を引くためにフォントを組み立てる必要があり、入力の形を別に決めなければならないからである。
- C の ABI の対象。
  [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の「実装しないこと」のとおりである。
- `sofel_woff::encode` の対象。
  信頼するフォントを入力とする関数だからである。
- `hint` と `type1` を行列に足すこと。
  [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) の実装の分である。
- 足す対象に、panic しないことのほかの性質を確かめさせること。
  往復の検査は [ADR 0206](0206-fuzz-round-trip-checks.md) で決める。

## 不変条件

なし。
この ADR は、fuzz の対象と CI の手順を決めるもので、ライブラリの振る舞いを変えない。
足す対象が確かめる性質 (panic しないこと) は、各入口の既存の決まりである。

## 受けいれ条件

- A1: 足した四つの対象と広げた `png` の対象が、`cargo +"$(cat fuzz/nightly.txt)" fuzz build` でビルドできる。
- A2: 足した四つの対象と `png` の対象を、手元で `sh fuzz/run.sh <対象> 60` で 60 秒ずつ動かし、panic が無いことを確かめる。
  手で確かめ、コマンドと結果を実装のプルリクエストに書く。
  panic が見つかったら、その直しは別のプルリクエストで行い、この ADR の実装はその後にする。
- A3: 変更ごとの CI の fuzz のジョブが、足した対象を含めて通る。
- A4: マージの後に、定期のワークフローを `workflow_dispatch` で一回動かし、足した対象がすべて通ることを確かめる。
  手で確かめ、実行の URL を実装のプルリクエストのコメントに書く。
- A5: 仕様書と `docs/readme.ja.md` が、「仕様書と README」のとおりに直っている。

## テスト設計

- A1 と A3 は CI で確かめる。
- A2 は、`sh fuzz/run.sh validate 60`、`sh fuzz/run.sh cvar 60`、`sh fuzz/run.sh attach 60`、`sh fuzz/run.sh text 60`、`sh fuzz/run.sh png 60` を動かして確かめる。
- A4 は、マージの後に `gh workflow run fuzz-scheduled.yml` を動かし、行列の四つの対象の結果を見る。
- A5 は、文書を読んで確かめる。

## トレードオフ

- 変更ごとの CI の runner が 4 個増える。
  各 60 秒と、nightly と cargo-fuzz の導入とビルドの時間が加わる。
- `sofel-cli` に依存すると、fuzz の crate のビルドの時間が延びる。
  コマンドラインの引数の解析を fuzz するには、この依存が要る。
- `text` の対象は、いくつもの関数を一つの入力で呼ぶので、一つの関数の深い経路に届くのは、関数ごとに対象を分けるより遅い。
  対象の数を抑えるための選択である。

## 参考文献

- [ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)、[ADR 0184](0184-fuzz-limits-seeds-and-dictionaries.md)、[ADR 0186](0186-fuzz-default-rss-limit-and-per-change-artifacts.md)、[ADR 0205](0205-differential-fuzz-against-harfbuzz.md)、[ADR 0206](0206-fuzz-round-trip-checks.md)
- [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)、[libFuzzer](https://llvm.org/docs/LibFuzzer.html)
