# ADR 0178: CI が取り込むツールの版とハッシュを固定し、エージェントの作業ファイルを Git で無視する

Status: accepted-pending

## 文脈

2026-12-08 のセキュリティの監査（[docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)）は、CI の依存の固定とエージェントの作業ファイルについて、低の指摘を二つ出した。

- 指摘 6: fuzz のジョブの nightly のツールチェーンと cargo-fuzz、wasmtime の版、adr-guard のアーカイブの期待のハッシュが、リポジトリで固定されていない。
- 指摘 8: `.claude/` が追跡されず、無視もされていない。

この ADR は、CI が取り込むこれらのツールの版をリポジトリに固定し、adr-guard のアーカイブの期待のハッシュをリポジトリに置くことを決める。
加えて、エージェントが作る作業ファイルを `.gitignore` で無視することを決める。
以下、Claude Code がリポジトリの中に作る `.claude/worktrees/` と `.claude/.cc-writes/` を「エージェントの作業ファイル」と呼ぶ。

## 調査した事項

調べたのは、ブランチ `codex/research-font-attacks`（main の `e078adc8` に、調査と監査の記録の二つのコミットを足したもの）である。

### CI の今の取り込み方

- fuzz のジョブは、`rustup toolchain install nightly --profile minimal` と `cargo +nightly install cargo-fuzz --locked` で、そのときの最新の nightly と cargo-fuzz を入れる（`.github/workflows/ci.yml:532-535`）。
- `bytecodealliance/actions/wasmtime/setup` は、アクションを SHA `9152e710…`（v1.1.3）で固定するが、`version` の入力を渡さない（`ci.yml:432`、`:512`、`:583`、`:646`、`bench.yml:71`、`release.yml:82`、`ghc-wasm.yml:41`）。
- adr-guard の v0.13.1 のアーカイブは、同じリリースの `SHA256SUMS` と照らすだけで、期待のハッシュはリポジトリに無い（`ci.yml:72-86`）。
- `adr` のジョブは、`tett23/adr-guard` のアクションを SHA `ab557691…`（v0.13.1）で使う（`ci.yml:678`）。
  アクションは、中で同じアーカイブと `SHA256SUMS` を取得して照らす（アクションの `action.yml:69-71`）。
  アクションの入力（`base`、`head`、`version`、`allow-status` など）に、期待のハッシュを渡すものは無い。
- `uses:` のアクションは、どれも 40 桁の SHA で固定している（監査の「問題が見つからなかった項目」）。
- ほかの取得物は、リポジトリの lock の SHA-256 と照らしている（`fonts.lock` と `scripts/fetch-fonts.sh`、`ucd.lock` と `scripts/fetch-ucd.sh`、`bench/wasi-sdk.lock` と `bench/fetch-wasi-sdk.sh`）。
- CI の `apt-get install` は、`poppler-utils`、`libpng-dev`、`libbrotli-dev`、`librsvg2-bin` を版の指定なしで入れる（`ci.yml:220-236`、`:605-606`）。

### wasmtime の setup アクション

`9152e710…` の `wasmtime/setup/action.yml` は、`version`（既定は `latest`）と `github_token` の二つの入力を持つ。
`dist/wasmtime/setup/index.js` は、`latest` のときにリリースの一覧から `tag_name` を取る。
そのため、`version` には `v48.0.11` の形のタグを渡す。
アクションは、取得したバイナリのハッシュを照らさず、`wasmtime --version` が動くことだけを確かめる。

### 2026-12-08 の版

- wasmtime の最新のリリースは `v48.0.11`（`gh api repos/bytecodealliance/wasmtime/releases/latest`）。
- cargo-fuzz の最新は `0.13.2`（`gh api repos/rust-fuzz/cargo-fuzz/releases/latest`）。
- 手元の `nightly-2026-11-01` は `rustc 1.101.0-nightly (f9ceb4a4d 2026-10-31)` で、cargo-fuzz は `0.13.2` である。
- adr-guard v0.13.1 の `SHA256SUMS` の x86_64 Linux の行は、`9b34725017bbd6da3eca2dc9eb95f17fb0a3cf8e8268c6d6ce666d757850f631  adr-guard-v0.13.1-x86_64-unknown-linux-gnu.tar.gz` である。

### `.claude/`

- `git status --porcelain=v1 --untracked-files=all .claude` は、`.claude/worktrees/agent-a615cc0baf92620d9/` と `.claude/worktrees/agent-a87cd85f564b8f20f/` を追跡していないファイルとして出す。
- `.gitignore` は `target/` の下を無視する六行を持ち、`.claude` の行は無い。
- `.claude/settings.json` などの設定のファイルは無い。
- `.claude/.cc-writes/` は空のディレクトリで、Git は空のディレクトリを出さないので、今は `git status` に現れない。

### ADR

- [ADR 0079](0079-update-adr-guard-to-v0.13.1.md) は、adr-guard を v0.13.1 にした。
- [ADR 0013](0013-benchmark-harness.md) は、wasi-sdk の版と SHA-256 を `bench/wasi-sdk.lock` に書く形を決めた。

## 実装すること

- fuzz のジョブ（[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md) が足す定期のワークフローを含む）は、nightly を `nightly-2026-11-01` に、cargo-fuzz を 0.13.2 に固定する。
  - nightly の日付は、新しいファイル `fuzz/nightly.txt` の一行に書き、各ワークフローはそのファイルから読む。
    ワークフローは二つ以上になるので、ワークフローの `env` ではなくファイル一つに置く。
  - cargo-fuzz は `cargo +"$NIGHTLY" install cargo-fuzz --version 0.13.2 --locked` で入れる。
  - `cargo +nightly` と書く箇所を残さず、すべて `cargo +"$NIGHTLY"` にする。
- `bytecodealliance/actions/wasmtime/setup` を使うすべての箇所に、`version: v48.0.11` を渡す。
- adr-guard のアーカイブの期待の SHA-256 を、リポジトリの `adr-guard.lock` に `<SHA-256>  <アーカイブの名前>`（空白二つ）の一行で書く。
  `ci.yml:72-86` の手順は、`SHA256SUMS` を取得せず、`sha256sum -c adr-guard.lock` で照らす。
- `.gitignore` に `/.claude/worktrees/` と `/.claude/.cc-writes/` を足す。
- 版を上げるときは、ADR を書かずに、この ADR の決めた場所の値を変える変更で上げる。
  上げても決定（どこに固定し、どう照らすか）は変わらず、値だけが変わるためである。
  上げる変更は、その版で CI の該当のジョブが通ることを確かめてからマージする。
- `docs/specifications/verification.md` の「正しさの検査」に、固定した場所と上げ方を書く。

## 実装しないこと

- `apt-get` で入れるパッケージの版を固定すること。
  ubuntu のランナーのリポジトリは、古い版を残さないので、版を固定するとランナーの更新で取得が失敗する。
  これらは PDF の画像化と比べるための参照のツールで、出力はテストの比較にだけ使い、成果物に入らない。
- wasmtime のバイナリのハッシュを照らすこと。
  アクションに照らす入力が無く、照らすにはアクションを使わずに取得の手順を書き直す必要がある。
  wasmtime はテストの実行にだけ使い、`release.yml` の成果物は `cargo` が作る。
- `.claude/` の全体を無視すること。
  `.claude/settings.json` などの、リポジトリで共有する設定を後で置けるようにするためである。
- `uses:` のアクションの固定のしかたを変えること（すでに SHA で固定している）。
- `adr` のジョブの `tett23/adr-guard` のアクションが中で取得するアーカイブを、`adr-guard.lock` で照らすこと。
  アクションには期待のハッシュを渡す入力が無く、照らすにはアクションの手順を `ci.yml` に写す必要がある。
  このジョブは、adr-guard の README の例のとおりにアクションで動かす決まりで、アクションは SHA で固定している。
  ハッシュを渡す入力は、adr-guard の側で足すべきもので、この ADR の範囲の外とする。

## 不変条件

なし。
この ADR は CI の設定の値と `.gitignore` の行を決めるだけで、ライブラリの振る舞いを変えない。

## 受けいれ条件

- A1: 実装のプルリクエストで、fuzz のジョブ、wasmtime を使うジョブ、adr-guard を入れるジョブが、固定した版で通る。
- A2: `rg -n '\+nightly\b|toolchain install nightly\b|install cargo-fuzz --locked$' .github/workflows` が何も出さず、`wasmtime/setup` を使うすべてのステップの `with:` に `version: v48.0.11` がある。
- A3: エージェントの作業ファイルがあるチェックアウトで、`git status --porcelain=v1 --untracked-files=all` が `.claude/worktrees/` と `.claude/.cc-writes/` の下のパスを出さない。
- A4: `adr-guard.lock` のハッシュを一文字変えると、`ci.yml:72-86` の adr-guard を入れる手順が失敗する。

## テスト設計

すべて手で確かめ、コマンドと結果を実装のプルリクエストに書く。

- A1: プルリクエストの CI の結果を見る。
- A2: 上の `rg` を動かして何も出ないことを見る。`rg -n -A3 'wasmtime/setup' .github/workflows` を動かし、各ステップの `version:` を読む。
- A3: `.claude/worktrees/` に worktree があり、`.claude/.cc-writes/` に一つファイルを置いたチェックアウトで、上のコマンドを動かす。
- A4: 手元で `adr-guard.lock` の値を変え、CI の手順と同じ `sha256sum -c` を動かして、失敗することを見る。

## トレードオフ

- 新しい nightly や wasmtime の修正は、版を上げる変更をするまで CI に入らない。
  そのかわり、上流の版の変化で CI が急に壊れることと、侵された上流の版を黙って取り込むことを避けられる。
- nightly の日付を固定すると、`fuzz/Cargo.lock` の依存がその nightly で動かなくなったときに、版を上げる変更が要る。

## 参考文献

- [docs/audits/2026-12-08-security-audit.md](../audits/2026-12-08-security-audit.md)
- [bytecodealliance/actions](https://github.com/bytecodealliance/actions)（`wasmtime/setup`、`9152e710e9f7182e4c29ad218e4f335a7b203613`）
- [rust-fuzz/cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
- [tett23/adr-guard v0.13.1](https://github.com/tett23/adr-guard/releases/tag/v0.13.1)
- [ADR 0013](0013-benchmark-harness.md)、[ADR 0079](0079-update-adr-guard-to-v0.13.1.md)、[ADR 0177](0177-fuzz-targets-for-untrusted-paths.md)
