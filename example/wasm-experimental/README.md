# WebAssembly (browser) example — experimental

VOICEVOX Core を `wasm32-unknown-emscripten` 向けにビルドし、ブラウザの Web Worker 上で音声合成するサンプルです。
ONNX Runtime は Emscripten の[サイドモジュール](https://emscripten.org/docs/compiling/Dynamic-Linking.html)（`libvoicevox_onnxruntime.so`）として別に配布し、実行時に `dlopen` で読み込みます。

## 必要なもの

- Rust 1.96.0（`wasm32-unknown-emscripten` ターゲット）
- [Emscripten SDK](https://emscripten.org/docs/getting_started/downloads.html) 4.0.8
- [onnxruntime-builder](https://github.com/VOICEVOX/onnxruntime-builder) の Emscripten 向けサイドモジュール（emsdk のバージョン、SIMD、`-fwasm-exceptions` を Core と揃えたもの）

以下では `EMSDK_PATH`（emsdk のディレクトリ）、`VOICEVOX_CORE_PATH`（このリポジトリのルート）、`ONNXRUNTIME_SIDE_MODULE`（サイドモジュールのパス）を使います。

## 手順

### 1. ツールチェーンの準備

```sh
rustup toolchain install 1.96.0 --profile minimal --target wasm32-unknown-emscripten

cd "${EMSDK_PATH}"
./emsdk install 4.0.8
./emsdk activate 4.0.8
source ./emsdk_env.sh
```

### 2. ビルド

```sh
cd "${VOICEVOX_CORE_PATH}"

export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER=emcc
# メインモジュールに含めるC/C++のコード(Open JTalk)も位置独立にする
export CFLAGS_wasm32_unknown_emscripten=-fPIC
export CXXFLAGS_wasm32_unknown_emscripten=-fPIC
export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS="\
  -C target-feature=+simd128 \
  -C link-arg=-sMAIN_MODULE=2 \
  -C link-arg=${ONNXRUNTIME_SIDE_MODULE} \
  -C link-arg=-sAUTOLOAD_DYLIBS=0 \
  -C link-arg=-sALLOW_MEMORY_GROWTH=1 \
  -C link-arg=-sINITIAL_MEMORY=1073741824 \
  -C link-arg=-sSTACK_SIZE=8388608 \
  -C link-arg=-sMODULARIZE=1 \
  -C link-arg=-sEXPORT_ES6=1 \
  -C link-arg=-sEXPORT_NAME=createVoicevoxCore \
  -C link-arg=-sENVIRONMENT=web,worker \
  -C link-arg=-sEXPORTED_RUNTIME_METHODS=FS,HEAPU8,ccall \
  -C link-arg=-sEXPORTED_FUNCTIONS=_main,_voicevox_wasm_load_onnxruntime,_voicevox_wasm_initialize,_voicevox_wasm_load_voice_model,_voicevox_wasm_metas,_voicevox_wasm_is_loaded_style,_voicevox_wasm_create_audio_query,_voicevox_wasm_create_accent_phrases,_voicevox_wasm_create_accent_phrases_from_kana,_voicevox_wasm_replace_mora_data,_voicevox_wasm_synthesis,_voicevox_wasm_tts,_voicevox_wasm_result_pointer,_voicevox_wasm_result_length"

cargo +1.96.0 build \
  --package voicevox_core_wasm \
  --bin wasm_browser_api_example \
  --target wasm32-unknown-emscripten \
  --profile c-api
```

サイドモジュールは、それが必要とするシンボルをメインモジュールから export させるためにリンク時に渡しますが、`-sAUTOLOAD_DYLIBS=0` により起動時には読み込まれません。
リンク時と別ビルドの ONNX Runtime を読み込むと、`dlopen` に失敗することがあります。

### 3. ファイルの配置

```sh
cp target/wasm32-unknown-emscripten/c-api/wasm_browser_api_example.{js,wasm} \
  example/wasm-experimental/
cp "${ONNXRUNTIME_SIDE_MODULE}" example/wasm-experimental/libvoicevox_onnxruntime.so
(cd model/sample.vvm && zip -r ../../example/wasm-experimental/sample.vvm .)
```

Open JTalk 辞書は `example/wasm-experimental/open_jtalk_dic_utf_8-1.11/` に配置します。

### 4. 実行

```sh
cd example/wasm-experimental
python3 -m http.server 8000
```

<http://localhost:8000/> を開き、読み込み完了後にテキストと Style ID を指定して「合成」を押します。
