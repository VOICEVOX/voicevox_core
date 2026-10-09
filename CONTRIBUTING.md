# 貢献者ガイド

> [!NOTE]
> まだ策定中です。

Issue を解決するプルリクエストを作成される際は、別の方と同じ Issue に取り組むことを避けるため、
Issue 側で取り組み始めたことを伝えるか、最初に Draft プルリクエストを作成してください。

[VOICEVOX 非公式 Discord サーバー](https://discord.gg/WMwWetrzuh)にて、開発の議論や雑談を行っています。気軽にご参加ください。

## Rust 以外の言語の API に関する方針

[APIデザイン ガイドライン](./docs/guide/dev/api-design.md)をご覧ください。

[cbindgen](https://crates.io/crates/cbindgen) が手元にインストールされているなら、それを使いヘッダファイルを生成することもできます。

## テスト

テストの方法は各言語ごとに異なります。各言語のreadmeを参照してください。

Rustのコードに対しては一般的なRustライブラリと同様、`cargo test`でテストできます。

```bash
cargo test # Rust APIのテストを実行
```

[`--include-ignored`]を付けることで[C API]のテストも一緒に実行できます。

```bash
cargo test -- --include-ignored # Rust APIとC APIをまとめてテスト
```

MIGraphXを使うテストは、環境変数`VVCORE_TEST_MIGRAPHX_ONNXRUNTIME`でMIGraphXに対応したONNX Runtime 1.17以降を指定したときだけ実行されます。指定しないときは何もせずに成功します。使用するVVMは`VVCORE_TEST_MIGRAPHX_VVM`で変更できます。

```bash
VVCORE_TEST_MIGRAPHX_ONNXRUNTIME=/path/to/libonnxruntime.so \
  cargo test -p voicevox_core --features load-onnxruntime --test migraphx -- --nocapture
```

[`--include-ignored`]: https://doc.rust-lang.org/reference/attributes/testing.html#the-ignore-attribute
[C API]: ./crates/voicevox_core_c_api/

## ダウンローダーの実行

```bash
cargo run -p downloader

# ヘルプを表示
cargo run -p downloader -- -h
```

## タイポチェック

[typos](https://github.com/crate-ci/typos) を使ってタイポのチェックを行っています。
[typos をインストール](https://github.com/crate-ci/typos#install) した後

```bash
typos
```

## GitHub Actions のバージョン固定

[pinact](https://github.com/suzuki-shunsuke/pinact) を使って GitHub Actions のバージョンを full-length commit SHA に固定しています。

```bash
# バージョンを固定する
pinact run

# バージョンを更新して固定する
pinact run --update --min-age 7
```

## CHANGELOG.mdの更新

プルリクエストにて[CHANGELOG.md](./CHANGELOG.md)も同時に更新するかどうかは任意です。しない場合は、メンテナが後から行います。

## プルリクエストにおけるCI

[Benchmarksワークフロー]の実行の都合上、たまに`CodSpeed Performance Analysis`が`failure`になることがあります。そうなった場合はアクセス権を持つ誰かが、Benchmarksワークフローをre-runします。実際にパフォーマンスが低下していると考えられる場合は、プルリクエスト内での議論ののち権限のある誰かが[「リグレッションの承認」]を行います。

[Benchmarksワークフロー]: ./.github/workflows/benchmarks.yml
[「リグレッションの承認」]: https://codspeed.io/docs/features/performance-checks#acknowledge-regressions-or-benchmark-drops
