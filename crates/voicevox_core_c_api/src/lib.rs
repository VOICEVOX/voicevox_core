// ここにある`#[doc]`はすべてrustdocではなくDoxygen向けのものである。
#![allow(
    clippy::doc_lazy_continuation,
    clippy::missing_safety_doc // safety documentation自体は書くが、Doxygenの慣習に従い`<dt>`で書く
)]

mod c_impls;
/// cbindgen:ignore
#[cfg(feature = "load-onnxruntime")]
mod compatible_engine;
mod drop_check;
mod helpers;
mod object;
mod result_code;
mod slice_owner;

use self::drop_check::C_STRING_DROP_CHECKER;
use self::helpers::{
    CApiError, ToCJson as _, UuidBytesExt as _, ValidateJson, accent_phrases_to_json,
    audio_query_model_to_json, ensure_utf8, into_result_code_with_error,
};
use self::object::{CApiObject, CApiObjectPtrExt as _};
use self::result_code::VoicevoxResultCode;
use self::slice_owner::{SliceElement, U8_SLICE_OWNER};
use anstream::{AutoStream, stream::RawStream};
use c_impls::{
    VoicevoxAudioFeaturePtrExt as _, VoicevoxSynthesizerPtrExt as _,
    VoicevoxVoiceModelFilePtrExt as _,
};
use chrono::SecondsFormat;
use colorchoice::ColorChoice;
use educe::Educe;
use ref_cast::RefCastCustom;
use std::env;
use std::ffi::{CStr, CString};
use std::fmt;
use std::io;
use std::mem::MaybeUninit;
use std::num::Saturating;
use std::os::raw::c_char;
use std::ptr::{self, NonNull};
use std::sync::Once;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::format::Writer;
use uuid::Uuid;
use voicevox_core::__internal::interop::{
    ApiNameInErrorMessages, ApiNamesInErrorMessages, AudioSegmentation,
    BlockingTextAnalyzerExt as _, DEFAULT_WORD_TYPE, InvalidAudioSegmentationError,
    ToJsonValue as _,
};
use voicevox_core::{
    AccentPhrase, AudioQuery, FrameAudioQuery, FramePhoneme, Mora, Note, Score, StyleId,
};

fn init_logger_once(mode: LibMode) {
    static ONCE: Once = Once::new();

    ONCE.call_once(|| {
        ApiNamesInErrorMessages::set(ApiNamesInErrorMessages {
            synthesizer_unload_voice_model: match mode {
                LibMode::Pub => {
                    ApiNameInErrorMessages::Some("voicevox_synthesizer_unload_voice_model")
                }
                #[cfg(feature = "load-onnxruntime")]
                LibMode::CompatibleEngine => ApiNameInErrorMessages::Na,
            },
        });

        let ansi = {
            // anstyle系のクレートを利用して次の2つを行う。
            //
            // * ANSI escape codeを出してよいかの判定（環境変数のチェックとisatty）
            // * 必要であれば`ENABLE_VIRTUAL_TERMINAL_PROCESSING`の有効化

            assert_eq!(
                ColorChoice::Auto,
                ColorChoice::global(),
                "`ColorChoice::write_global` should not have been called",
            );

            AutoStream::choice(&out()) != ColorChoice::Never
                && anstyle_query::term_supports_ansi_color()
                && anstyle_query::windows::enable_ansi_colors().unwrap_or(true)
        };

        tracing_subscriber::fmt()
            .with_env_filter(if env::var_os(EnvFilter::DEFAULT_ENV).is_some() {
                EnvFilter::from_default_env()
            } else {
                "error,voicevox_core=info,voicevox_core_c_api=info,ort=warn".into()
            })
            .with_timer(local_time as fn(&mut Writer<'_>) -> _)
            .with_ansi(ansi)
            .with_writer(out)
            .init();
    });

    fn local_time(wtr: &mut Writer<'_>) -> fmt::Result {
        // ローカル時刻で表示はするが、そのフォーマットはtracing-subscriber本来のものに近いようにする。
        // https://github.com/tokio-rs/tracing/blob/tracing-subscriber-0.3.16/tracing-subscriber/src/fmt/time/datetime.rs#L235-L241
        wtr.write_str(&chrono::Local::now().to_rfc3339_opts(SecondsFormat::Micros, false))
    }

    fn out() -> impl RawStream {
        io::stderr()
    }
}

#[derive(Clone, Copy)]
enum LibMode {
    Pub,
    #[cfg(feature = "load-onnxruntime")]
    CompatibleEngine,
}

macro_rules! deprecated_fn_impl {
    ($deprecated_fn_name:literal, $imp:ident($($args:tt)*)) => {{
        init_logger_once(LibMode::Pub);

        static WARNING: std::sync::Once = std::sync::Once::new();
        WARNING.call_once(|| {
            tracing::warn!(
                "'{}' is deprecated. use '{}' instead",
                $deprecated_fn_name,
                stringify!($imp),
            );
        });

        $imp($($args)*)
    }};
}

/// フレームレート。
///
/// 音声の秒数は`frame_length / VOICEVOX_FRAME_RATE`で表せる。
///
/// \note
/// この定数は将来的に削除される可能性がある。例えば、<code><a href="../rust_api/voicevox_core/struct.StyleMeta.html">StyleMeta</a>::frame_rate</code>というフィールドに置き換えられる可能性がある。
///
/// \orig-impl{VOICEVOX_FRAME_RATE}
pub const VOICEVOX_FRAME_RATE: f64 = 93.75;

const _: () = assert!(VOICEVOX_FRAME_RATE == voicevox_core::FRAME_RATE);

// TODO: https://github.com/mozilla/cbindgen/issues/927
//#[cfg(feature = "load-onnxruntime")]
//pub const VOICEVOX_ONNXRUNTIME_LIB_RECOMMENDED_NAME: &CStr = ..;
//#[cfg(feature = "load-onnxruntime")]
//pub const VOICEVOX_ONNXRUNTIME_LIB_RECOMMENDED_VERSION: &CStr = ..;

// ドキュメントでの説明を円滑にするためだけに存在。この変数自体がユーザーからアクセスしづらいことについては許容する。
/// このライブラリにおいて、空の`uint8_t`の配列を表すポインタ。
///
/// このポインタが指す先は未初期化の値であり、読み書きされるべきではない。
#[unsafe(no_mangle)]
pub static voicevox_empty_bytes: &MaybeUninit<u8> = SliceElement::REF_FOR_EMPTY;

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 必要なONNX Runtime 1.xの最小マイナーバージョンを取得する。
///
/// @return 必要な最小マイナーバージョン
///
/// \orig-impl{voicevox_get_onnxruntime_lib_min_required_minor_version}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_get_onnxruntime_lib_min_required_minor_version() -> u32 {
    init_logger_once(LibMode::Pub);
    VoicevoxOnnxruntime::LIB_MIN_REQUIRED_MINOR_VERSION
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// サポートされるONNX Runtime 1.xの最大マイナーバージョンを取得する。
///
/// @return サポートされる最大マイナーバージョン
///
/// \orig-impl{voicevox_get_onnxruntime_lib_max_supported_minor_version}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_get_onnxruntime_lib_max_supported_minor_version() -> u32 {
    init_logger_once(LibMode::Pub);
    VoicevoxOnnxruntime::LIB_MAX_SUPPORTED_MINOR_VERSION
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 推奨されるONNX Runtimeの動的ライブラリの、バージョン付きのファイル名。
///
/// WindowsとAndroidでは ::voicevox_get_onnxruntime_lib_recommended_unversioned_filename と同じ。
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSを除くプラットフォームで利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \orig-impl{voicevox_get_onnxruntime_lib_recommended_versioned_filename}
#[cfg(feature = "load-onnxruntime")]
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_get_onnxruntime_lib_recommended_versioned_filename() -> *const c_char {
    init_logger_once(LibMode::Pub);
    const FILENAME: &CStr = VoicevoxOnnxruntime::LIB_RECOMMENDED_VERSIONED_FILENAME;
    C_STRING_DROP_CHECKER.blacklist(FILENAME).as_ptr()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 推奨されるONNX Runtimeの動的ライブラリの、バージョン無しのファイル名。
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSを除くプラットフォームで利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \orig-impl{voicevox_get_onnxruntime_lib_recommended_unversioned_filename}
#[cfg(feature = "load-onnxruntime")]
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_get_onnxruntime_lib_recommended_unversioned_filename() -> *const c_char {
    init_logger_once(LibMode::Pub);
    const FILENAME: &CStr = VoicevoxOnnxruntime::LIB_RECOMMENDED_UNVERSIONED_FILENAME;
    C_STRING_DROP_CHECKER.blacklist(FILENAME).as_ptr()
}

/// ::voicevox_onnxruntime_load_once のオプション。
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSを除くプラットフォームで利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \no-orig-impl{VoicevoxLoadOnnxruntimeOptions}
#[cfg(feature = "load-onnxruntime")]
#[repr(C)]
pub struct VoicevoxLoadOnnxruntimeOptions {
    /// ONNX Runtimeのファイル名（モジュール名）もしくはファイルパスを指定する。
    ///
    /// `dlopen`/[`LoadLibraryExW`](https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-loadlibraryexw)の引数に使われる。デフォルトは ::voicevox_get_onnxruntime_lib_recommended_versioned_filename と同じ。
    filename: *const c_char,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトの ::voicevox_onnxruntime_load_once のオプションを生成する。
///
/// @return デフォルトの ::voicevox_onnxruntime_load_once のオプション
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSを除くプラットフォームで利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \no-orig-impl{voicevox_make_default_load_onnxruntime_options}
#[cfg(feature = "load-onnxruntime")]
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_load_onnxruntime_options() -> VoicevoxLoadOnnxruntimeOptions
{
    init_logger_once(LibMode::Pub);
    let filename = VoicevoxOnnxruntime::LIB_RECOMMENDED_VERSIONED_FILENAME;
    let filename = C_STRING_DROP_CHECKER.blacklist(filename).as_ptr();
    VoicevoxLoadOnnxruntimeOptions { filename }
}

// https://github.com/mozilla/cbindgen/issues/967
/// ONNX Runtime。
///
/// シングルトンであり、インスタンスは高々一つ。
///
/// ```c
/// const VoicevoxOnnxruntime *ort1;
/// voicevox_onnxruntime_load_once(
///     voicevox_make_default_load_onnxruntime_options(), &ort1);
/// const VoicevoxOnnxruntime *ort2 = voicevox_onnxruntime_get();
/// assert(ort1 == ort2);
/// ```
///
/// \orig-impl{VoicevoxOnnxruntime}
#[cfg(false)]
pub struct VoicevoxOnnxruntime(!);

/// cbindgen:ignore
#[derive(RefCastCustom)]
#[repr(transparent)]
pub struct VoicevoxOnnxruntime(voicevox_core::blocking::Onnxruntime);

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxOnnxruntime のインスタンスが既に作られているならそれを得る。
///
/// 作られていなければ`NULL`を返す。
///
/// @returns ::VoicevoxOnnxruntime のインスタンス
///
/// \orig-impl{voicevox_onnxruntime_get}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_onnxruntime_get() -> Option<&'static VoicevoxOnnxruntime> {
    VoicevoxOnnxruntime::get()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ONNX Runtimeをロードして初期化する。
///
/// 対象のONNX Runtimeのマイナーバージョンは ::voicevox_get_onnxruntime_lib_min_required_minor_version 以上でなければならない。 ::voicevox_get_onnxruntime_lib_max_supported_minor_version よりも大きい場合は警告を出す。
///
/// 一度成功したら、以後は引数を無視して同じ参照を返す。
///
/// @param [in] options オプション
/// @param [out] out_onnxruntime ::VoicevoxOnnxruntime のインスタンス
///
/// @returns 結果コード
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSを除くプラットフォームで利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \safety{
/// - `options.filename`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `out_onnxruntime`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_onnxruntime_load_once}
#[cfg(feature = "load-onnxruntime")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_onnxruntime_load_once(
    options: VoicevoxLoadOnnxruntimeOptions,
    out_onnxruntime: NonNull<&'static VoicevoxOnnxruntime>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let filename = unsafe {
        // SAFETY: ユーザーに要求している条件で十分
        CStr::from_ptr(options.filename)
    };
    into_result_code_with_error((|| {
        let instance = VoicevoxOnnxruntime::load_once(filename)?;
        unsafe {
            // SAFETY: ユーザーに要求している条件で十分
            out_onnxruntime.write_unaligned(instance);
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ONNX Runtimeを初期化する。
///
/// リンクされているONNX Runtimeのマイナーバージョンが ::voicevox_get_onnxruntime_lib_min_required_minor_version よりも小さい場合失敗する。 ::voicevox_get_onnxruntime_lib_max_supported_minor_version よりも大きい場合は警告を出す。
///
/// 一度成功したら以後は同じ参照を返す。
///
/// @param [out] out_onnxruntime ::VoicevoxOnnxruntime のインスタンス
///
/// @returns 結果コード
///
/// \availability{
///   [リリース](https://github.com/voicevox/voicevox_core/releases)されているライブラリではiOSでのみ利用可能。詳細は<a href="#voicevox-core-availability">ファイルレベルの"Availability"の節</a>を参照。
/// }
///
/// \safety{
/// - `out_onnxruntime`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_onnxruntime_init_once}
#[cfg(feature = "link-onnxruntime")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_onnxruntime_init_once(
    out_onnxruntime: NonNull<&'static VoicevoxOnnxruntime>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let instance = VoicevoxOnnxruntime::init_once()?;
        unsafe {
            // SAFETY: ユーザーに要求している条件で十分
            out_onnxruntime.write_unaligned(instance);
        }
        Ok(())
    })())
}

/// テキスト解析器としてのOpen JTalk。
///
/// <b>構築</b>(_construction_)は ::voicevox_open_jtalk_rc_new で行い、<b>破棄</b>(_destruction_)は ::voicevox_open_jtalk_rc_delete で行う。
///
/// 参照カウント方式のスマートポインタ(reference-counted smart pointer)であり、
/// ::voicevox_synthesizer_new に渡されるときには参照カウンタがインクリメントされる形でオブジェクトの共有が行われる。
///
/// \example{
/// ```c
/// OpenJtalkRc *open_jtalk;
/// voicevox_open_jtalk_rc_new("./open_jtalk_dic_utf_8-1.11", &open_jtalk);
/// // ⋮
/// voicevox_open_jtalk_rc_delete(open_jtalk);
/// ```
/// }
///
/// \orig-impl{OpenJtalkRc}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct OpenJtalkRc {
    _padding: MaybeUninit<[u8; 1]>,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::OpenJtalkRc を<b>構築</b>(_construct_)する。
///
/// 解放は ::voicevox_open_jtalk_rc_delete で行う。
///
/// @param [in] open_jtalk_dic_dir 辞書ディレクトリを指すUTF-8のパス
/// @param [out] out_open_jtalk 構築先
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// OpenJtalkRc *open_jtalk;
/// voicevox_open_jtalk_rc_new("./open_jtalk_dic_utf_8-1.11", &open_jtalk);
/// ```
/// }
///
/// \safety{
/// - `open_jtalk_dic_dir`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `out_open_jtalk`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_open_jtalk_rc_new}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_open_jtalk_rc_new(
    open_jtalk_dic_dir: *const c_char,
    out_open_jtalk: NonNull<NonNull<OpenJtalkRc>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let open_jtalk_dic_dir = ensure_utf8(unsafe { CStr::from_ptr(open_jtalk_dic_dir) })?;
        let open_jtalk = OpenJtalkRc::new(open_jtalk_dic_dir)?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { out_open_jtalk.write_unaligned(open_jtalk) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// OpenJtalkの使うユーザー辞書を設定する。
///
/// この関数を呼び出した後にユーザー辞書を変更した場合、再度この関数を呼び出す必要がある。
///
/// @param [in] open_jtalk Open JTalkのオブジェクト
/// @param [in] user_dict ユーザー辞書
///
/// \orig-impl{voicevox_open_jtalk_rc_use_user_dict}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_open_jtalk_rc_use_user_dict(
    open_jtalk: *const OpenJtalkRc,
    user_dict: *const VoicevoxUserDict,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        open_jtalk.body().use_user_dict(&user_dict.body())?;
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 日本語のテキストを解析する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] open_jtalk Open JTalkのオブジェクト
/// @param [in] text UTF-8の日本語テキスト
/// @param [out] output_accent_phrases_json 生成先
///
/// \orig-impl{voicevox_open_jtalk_rc_use_user_dict}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_open_jtalk_rc_analyze(
    open_jtalk: *const OpenJtalkRc,
    text: *const c_char,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let text = unsafe {
        // SAFETY: The safety contract must be upheld by the caller.
        CStr::from_ptr(text)
    };
    into_result_code_with_error((|| {
        let accent_phrases = &open_jtalk.body().analyze_(ensure_utf8(text)?)?;
        let accent_phrases = serde_json::to_string(accent_phrases).expect("should not fail");
        let accent_phrases = CString::new(accent_phrases).expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::OpenJtalkRc を<b>破棄</b>(_destruct_)する。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] open_jtalk 破棄対象。nullable
///
/// \example{
/// ```c
/// voicevox_open_jtalk_rc_delete(open_jtalk);
/// ```
/// }
///
/// \no-orig-impl{voicevox_open_jtalk_rc_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_open_jtalk_rc_delete(open_jtalk: *mut OpenJtalkRc) {
    init_logger_once(LibMode::Pub);
    open_jtalk.drop_body();
}

/// ::voicevox_synthesizer_load_voice_model の実行時に、同じIDの ::VoicevoxVoiceModelFile が既に読み込まれていたときのふるまい。
///
/// \orig-impl{VoicevoxOnExistingVoiceModelId}
#[repr(i32)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[allow(
    non_camel_case_types,
    reason = "実際に公開するC APIとの差異をできるだけ少なくするため"
)]
pub enum VoicevoxOnExistingVoiceModelId {
    /// エラーにする。デフォルトのふるまい
    VOICEVOX_ON_EXISTING_VOICE_MODEL_ID_ERROR = 0,
    /// 再読み込みする。
    ///
    /// VOICEVOX
    /// COREでは、長文のテキストを一度に音声合成するとCPU/GPUメモリが大量に占有されたままになる。再読み込みを行うとメモリの使用量が元に戻る。
    ///
    /// ただし以下の条件を満たす場合、満たさなくなるまで古いメモリは解放されない。
    ///
    /// - 指定された音声モデルを使った処理が実行中。
    VOICEVOX_ON_EXISTING_VOICE_MODEL_ID_RELOAD = 1,
    /// 何もしない
    VOICEVOX_ON_EXISTING_VOICE_MODEL_ID_SKIP = 2,
}

/// ハードウェアアクセラレーションモードを設定する設定値。
///
/// \orig-impl{VoicevoxAccelerationMode}
#[repr(i32)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[allow(
    non_camel_case_types,
    reason = "実際に公開するC APIとの差異をできるだけ少なくするため"
)]
pub enum VoicevoxAccelerationMode {
    /// 実行環境に合った適切なハードウェアアクセラレーションモードを選択する
    VOICEVOX_ACCELERATION_MODE_AUTO = 0,
    /// ハードウェアアクセラレーションモードを"CPU"に設定する
    VOICEVOX_ACCELERATION_MODE_CPU = 1,
    /// ハードウェアアクセラレーションモードを"GPU"に設定する
    VOICEVOX_ACCELERATION_MODE_GPU = 2,
}

/// ::voicevox_synthesizer_new のオプション。
///
/// \no-orig-impl{VoicevoxInitializeOptions}
#[repr(C)]
pub struct VoicevoxInitializeOptions {
    /// ハードウェアアクセラレーションモード
    acceleration_mode: VoicevoxAccelerationMode,
    /// CPU利用数を指定
    /// 0を指定すると環境に合わせたCPUが利用される
    cpu_num_threads: u16,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトの初期化オプションを生成する
/// @return デフォルト値が設定された初期化オプション
///
/// \no-orig-impl{voicevox_make_default_initialize_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_initialize_options() -> VoicevoxInitializeOptions {
    init_logger_once(LibMode::Pub);
    VoicevoxInitializeOptions::default()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// voicevoxのバージョンを取得する。
/// @return SemVerでフォーマットされたバージョン。
///
/// \orig-impl{voicevox_get_version}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_get_version() -> *const c_char {
    init_logger_once(LibMode::Pub);
    return C_STRING_DROP_CHECKER.blacklist(VERSION).as_ptr();

    const VERSION: &CStr = if let Ok(version) =
        CStr::from_bytes_with_nul(concat!(env!("CARGO_PKG_VERSION"), '\0').as_bytes())
    {
        version
    } else {
        panic!("`$CARGO_PKG_VERSION` should be a SemVer, so it should not contain `\\0`");
    };
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VOICEVOX_FRAME_RATE を返す。
///
/// @return ::VOICEVOX_FRAME_RATE
///
/// \orig-impl{voicevox_get_frame_rate}
#[unsafe(no_mangle)]
pub const extern "C" fn voicevox_get_frame_rate() -> f64 {
    VOICEVOX_FRAME_RATE
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AccentPhraseの配列からAudioQueryを作る。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] accent_phrases_json AccentPhraseの配列のJSON文字列
/// @param [out] output_accent_phrases_json 生成先
///
/// \safety{
/// - `accent_phrases_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_query_create_from_accent_phrases}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_query_create_from_accent_phrases(
    accent_phrases_json: *const c_char,
    output_audio_query_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let accent_phrases_json = unsafe {
        // SAFETY: The safety contract must be upheld by the caller.
        CStr::from_ptr(accent_phrases_json)
    };
    into_result_code_with_error((|| {
        let accent_phrases = ValidateJson::from_json_without_validation(accent_phrases_json)?;
        let audio_query = &AudioQuery::from_accent_phrases(accent_phrases);
        let audio_query = serde_json::to_string(audio_query).expect("should not fail");
        let audio_query = CString::new(audio_query).expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_audio_query_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(audio_query).into_raw());
        }
        Ok(())
    })())
}

/// ::voicevox_audio_query_frame_length のオプション。
///
/// \no-orig-impl{VoicevoxAudioQueryFrameLengthOptions}
#[repr(C)]
pub struct VoicevoxAudioQueryFrameLengthOptions {
    /// [`AccentPhrase::is_interrogative`](../rust_api/voicevox_core/struct.AccentPhrase.html#structfield.is_interrogative)を認識するかどうか
    enable_interrogative_upspeak: bool,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトの `voicevox_audio_query_frame_length` のオプションを生成する。
///
/// @return デフォルト値が設定された `voicevox_audio_query_frame_length` のオプション
///
/// \no-orig-impl{voicevox_make_default_audio_query_frame_length_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_audio_query_frame_length_options()
-> VoicevoxAudioQueryFrameLengthOptions {
    init_logger_once(LibMode::Pub);
    Default::default()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 音声の総フレーム数を算出する。
///
/// 音声の秒数は、フレーム数を ::VOICEVOX_FRAME_RATE で割った値で表せる。
///
/// 算出した値は[`SIZE_MAX`]で飽和する。算出方法は以下の通り。
///
/// 1. 以下の秒数を32-bit浮動小数点数として解釈して集める。
///     - [`AudioQuery::pre_phoneme_length`]
///     - [`AudioQuery::accent_phrases`]の要素ごとに
///         - [`AccentPhrase::moras`]の要素ごとに
///             - [`Mora::consonant_length`]
///             - [`Mora::vowel_length`]
///         - ::VoicevoxAudioQueryFrameLengthOptions::enable_interrogative_upspeak
///           かつ[`AccentPhrase::is_interrogative`]かつ`moras`の最後の[`Mora::pitch`]が`0.0`以外のとき、`0.15`秒
///         - [`AccentPhrase::pause_mora`]の`Mora::consonant_length`（通常はない）
///         - `AccentPhrase::pause_mora`の`Mora::vowel_length`
///     - [`AudioQuery::post_phoneme_length`]
/// 2. それぞれの秒数を`secs`として、対応するフレーム長を`round_ties_even(round_ties_even(secs * (float)VOICEVOX_FRAME_RATE) / speed_scale)`として算出する。ここで`round_ties_even`は[Rustの`f32::round_ties_even`]であり、libmの[`roundevenf(3)`]と同様IEEE 754の`roundToIntegralTiesToEven`演算を行う。[`AudioQuery::speed_scale`]も32-bit浮動小数点数として解釈し、乗算と除算も32-bit浮動小数点数上で行う。
/// 3. 各フレーム長を足し合わせる。
///
/// `AudioQuery`に対応する音声の長さは将来的に変わる可能性がある。例えば、秒数を64-bit浮動小数点数として解釈しているVOICEVOX
/// ENGINEと挙動を揃える可能性がある。
///
/// [`SIZE_MAX`]: https://en.cppreference.com/c/types/limits
/// [`AudioQuery::pre_phoneme_length`]: ../rust_api/voicevox_core/struct.AudioQuery.html#structfield.pre_phoneme_length
/// [`AudioQuery::accent_phrases`]: ../rust_api/voicevox_core/struct.AudioQuery.html#structfield.accent_phrases
/// [`AccentPhrase::moras`]: ../rust_api/voicevox_core/struct.AccentPhrase.html#structfield.moras
/// [`Mora::consonant_length`]: ../rust_api/voicevox_core/struct.Mora.html#structfield.consonant_length
/// [`Mora::vowel_length`]: ../rust_api/voicevox_core/struct.Mora.html#structfield.vowel_length
/// [`AccentPhrase::is_interrogative`]: ../rust_api/voicevox_core/struct.AccentPhrase.html#structfield.is_interrogative
/// [`Mora::pitch`]: ../rust_api/voicevox_core/struct.Mora.html#structfield.pitch
/// [`AccentPhrase::pause_mora`]: ../rust_api/voicevox_core/struct.AccentPhrase.html#structfield.pause_mora
/// [`AudioQuery::post_phoneme_length`]: ../rust_api/voicevox_core/struct.AudioQuery.html#structfield.post_phoneme_length
/// [Rustの`f32::round_ties_even`]: https://doc.rust-lang.org/stable/std/primitive.f32.html#method.round_ties_even
/// [`roundevenf(3)`]: https://en.cppreference.com/w/c/numeric/math/roundeven
/// [`AudioQuery::speed_scale`]: ../rust_api/voicevox_core/struct.AudioQuery.html#structfield.speed_scale
///
/// @param [in] audio_query_json `AudioQuery`型のJSON
/// @param [in] options オプション
/// @param [out] output_frame_length 算出した総フレーム数の出力先
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_UTF8_INPUT_ERROR または ::VOICEVOX_RESULT_INVALID_AUDIO_QUERY_ERROR
///
/// \examples{
/// ```c
/// char *query = NULL;
/// VoicevoxAudioFeature *audio = NULL;
///
/// VoicevoxResultCode voicevox_result = VOICEVOX_RESULT_OK;
///
/// #define TRY(result)                                                            \
///   do {                                                                         \
///     voicevox_result = result;                                                  \
///     if (voicevox_result != VOICEVOX_RESULT_OK) {                               \
///       goto cleanup;                                                            \
///     }                                                                          \
///   } while (0)
/// ```
///
/// ```c
/// TRY(voicevox_synthesizer_create_audio_query(
///     synth, "こんにちは、音声合成の世界へようこそ？", WHATEVER_STYLE1,
///     &query));
///
/// TRY(voicevox_synthesizer_create_audio_feature(
///     synth, query, WHATEVER_STYLE2, voicevox_make_default_synthesis_options(),
///     &audio));
///
/// size_t frame_length_of_audio_query;
/// TRY(voicevox_audio_query_frame_length(
///     query, voicevox_make_default_audio_query_frame_length_options(),
///     &frame_length_of_audio_query));
///
/// const size_t frame_length_of_audio_feature = voicevox_audio_feature_len(audio);
///
/// assert(frame_length_of_audio_query == frame_length_of_audio_feature);
/// ```
///
/// ```c
/// size_t to_frame_length(float secs, float speed_scale) {
///   const float kFrameRate = (float)VOICEVOX_FRAME_RATE;
///   return roundevenf(roundevenf(secs * kFrameRate) / speed_scale);
/// }
///
/// int main(void) {
///   // …
///
///   // speed_scale         = 1.2f
///   // pre_phoneme_length  = 3.3f
///   // post_phoneme_length = 4.4f
///   const char *kQuery = "{\n"
///                        "  \"accent_phrases\": [],\n"
///                        "  \"speedScale\": 1.2,\n"
///                        "  \"pitchScale\": 0.0,\n"
///                        "  \"intonationScale\": 1.0,\n"
///                        "  \"volumeScale\": 1.0,\n"
///                        "  \"prePhonemeLength\": 3.3,\n"
///                        "  \"postPhonemeLength\": 4.4,\n"
///                        "  \"outputSamplingRate\": 24000,\n"
///                        "  \"outputStereo\": false\n"
///                        "}\n";
///
///   size_t frame_length;
///   TRY(voicevox_audio_query_frame_length(
///       kQuery, voicevox_make_default_audio_query_frame_length_options(),
///       &frame_length));
///
///   assert(frame_length ==
///          // `speed_scale`, `pre_phoneme_length`
///          to_frame_length(3.3f, 1.2f)
///              // `speed_scale`, `consonant_length`, `vowel_length`,
///              // `is_interrogative`
///              + 0
///              // `speed_scale`, `post_phoneme_length`
///              + to_frame_length(4.4f, 1.2f));
///
///   // …
/// }
/// ```
///
/// ```c
/// // speed_scale = FLT_MIN
/// const char *kQuery = "{\n"
///                      "  \"accent_phrases\": [],\n"
///                      "  \"speedScale\": 1.1754943508222875e-38,\n"
///                      "  \"pitchScale\": 0.0,\n"
///                      "  \"intonationScale\": 1.0,\n"
///                      "  \"volumeScale\": 1.0,\n"
///                      "  \"prePhonemeLength\": 0.1,\n"
///                      "  \"postPhonemeLength\": 0.1,\n"
///                      "  \"outputSamplingRate\": 24000,\n"
///                      "  \"outputStereo\": false\n"
///                      "}\n";
///
/// size_t frame_length;
/// TRY(voicevox_audio_query_frame_length(
///     kQuery, voicevox_make_default_audio_query_frame_length_options(),
///     &frame_length));
///
/// assert(frame_length == SIZE_MAX);
/// ```
/// }
///
/// \safety{
/// - `audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_frame_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_query_frame_length}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_query_frame_length(
    audio_query_json: *const c_char,
    options: VoicevoxAudioQueryFrameLengthOptions,
    output_frame_length: NonNull<usize>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let audio_query_json = unsafe { CStr::from_ptr(audio_query_json) };
    into_result_code_with_error((|| {
        let Saturating(frame_length) = AudioQuery::from_json_without_validation(audio_query_json)?
            .frame_length()
            .enable_interrogative_upspeak(options.enable_interrogative_upspeak)
            .calculate();
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output_frame_length.write_unaligned(frame_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`AudioQuery`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下のいずれかの条件を満たすことである。
///
/// - [Rust APIの`AudioQuery`型]としてデシリアライズ不可、もしくはJSONとして不正。
/// - `accent_phrases`の要素のうちいずれかが、 ::voicevox_accent_phrase_validate でエラーになる。
///
/// [Rust APIの`AudioQuery`型]: ../rust_api/voicevox_core/struct.AudioQuery.html
///
/// @param [in] audio_query_json `AudioQuery`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_AUDIO_QUERY_ERROR
///
/// \safety{
/// - `audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_query_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_query_validate(
    audio_query_json: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let audio_query_json = unsafe { CStr::from_ptr(audio_query_json) };
    into_result_code_with_error(AudioQuery::validate_json(audio_query_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`AccentPhrase`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下のいずれかの条件を満たすことである。
///
/// - [Rust APIの`AccentPhrase`型]としてデシリアライズ不可、もしくはJSONとして不正。
/// - `moras`もしくは`pause_mora`の要素のうちいずれかが、 ::voicevox_mora_validate でエラーになる。
/// - `accent`が`moras`の数を超過している。
///
/// [Rust APIの`AccentPhrase`型]: ../rust_api/voicevox_core/struct.AccentPhrase.html
///
/// @param [in] accent_phrase_json `AccentPhrase`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_ACCENT_PHRASE_ERROR
///
/// \safety{
/// - `accent_phrase_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_accent_phrase_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_accent_phrase_validate(
    accent_phrase_json: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let accent_phrase_json = unsafe { CStr::from_ptr(accent_phrase_json) };
    into_result_code_with_error(AccentPhrase::validate_json(accent_phrase_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`Mora`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下のいずれかの条件を満たすことである。
///
/// - [Rust APIの`Mora`型]としてデシリアライズ不可、もしくはJSONとして不正。
/// - `consonant`と`consonant_length`の有無が不一致。
///
/// [Rust APIの`Mora`型]: ../rust_api/voicevox_core/struct.Mora.html
///
/// @param [in] mora_json `Mora`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_MORA_ERROR
///
/// \safety{
/// - `mora_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_mora_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_mora_validate(mora_json: *const c_char) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let mora_json = unsafe { CStr::from_ptr(mora_json) };
    into_result_code_with_error(Mora::validate_json(mora_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`Score`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下のいずれかの条件を満たすことである。
///
/// - [Rust APIの`Score`型]としてデシリアライズ不可、もしくはJSONとして不正。
/// - `notes`の要素のうちいずれかが、 ::voicevox_note_validate でエラーになる。
/// - `notes`が空であるか、もしくは先頭が音符。
///
/// [Rust APIの`Score`型]: ../rust_api/voicevox_core/struct.Score.html
///
/// @param [in] score_json `Score`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_SCORE_ERROR
///
/// \safety{
/// - `score_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_score_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_score_validate(score_json: *const c_char) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let score_json = unsafe { CStr::from_ptr(score_json) };
    into_result_code_with_error(Score::validate_json(score_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`Note`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下のいずれかの条件を満たすことである。
///
/// - [Rust APIの`Note`型]としてデシリアライズ不可、もしくはJSONとして不正。
/// - `key`が`null`かつ`lyric`が`""`以外。
/// - `key`が非`null`かつ`lyric`が`""`。
///
/// [Rust APIの`Note`型]: ../rust_api/voicevox_core/struct.Note.html
///
/// @param [in] note_json `Note`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_NOTE_ERROR
///
/// \safety{
/// - `note_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_note_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_note_validate(note_json: *const c_char) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let note_json = unsafe { CStr::from_ptr(note_json) };
    into_result_code_with_error(Note::validate_json(note_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`FrameAudioQuery`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下の条件を満たすことである。
///
/// - [Rust APIの`FrameAudioQuery`型]としてデシリアライズ不可、もしくはJSONとして不正。
///
/// [Rust APIの`FrameAudioQuery`型]: ../rust_api/voicevox_core/struct.FrameAudioQuery.html
///
/// @param [in] frame_audio_query_json `FrameAudioQuery`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_FRAME_AUDIO_QUERY_ERROR
///
/// \safety{
/// - `frame_audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_frame_audio_query_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_frame_audio_query_validate(
    frame_audio_query_json: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let frame_audio_query_json = unsafe { CStr::from_ptr(frame_audio_query_json) };
    into_result_code_with_error(FrameAudioQuery::validate_json(frame_audio_query_json).map(|_| ()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられたJSONが`FramePhoneme`型として不正であるときエラーを返す。
///
/// 不正であるとは、以下の条件を満たすことである。
///
/// - [Rust APIの`FramePhoneme`型]としてデシリアライズ不可、もしくはJSONとして不正。
///
/// [Rust APIの`FramePhoneme`型]: ../rust_api/voicevox_core/struct.FramePhoneme.html
///
/// @param [in] frame_phoneme_json `FramePhoneme`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_FRAME_PHONEME_ERROR
///
/// \safety{
/// - `frame_phoneme_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \no-orig-impl{voicevox_frame_phoneme_validate}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_frame_phoneme_validate(
    frame_phoneme_json: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    // SAFETY: The safety contract must be upheld by the caller.
    let frame_phoneme_json = unsafe { CStr::from_ptr(frame_phoneme_json) };
    into_result_code_with_error(FramePhoneme::validate_json(frame_phoneme_json).map(|_| ()))
}

// FIXME: 不正な楽譜に対するエラー（`VOICEVOX_RESULT_INVALID_SCORE_ERROR`）の説明をRust APIの`ensure_compatible`と揃える
// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられた楽譜と歌唱合成用のクエリの組み合わせが、基本周波数と音量の生成に利用できるかどうかを確認する。
///
/// 次のうちどれかを満たすならエラーを返す。
///
/// - `score_json`が ::voicevox_score_validate でエラーになる。
/// - `frame_audio_query_json`が ::voicevox_frame_audio_query_validate でエラーになる。
/// - `notes`が表す音素ID列と、`phonemes`が表す音素ID列が等しくない。ただし異なる音素の表現が同一のIDを表すことがある。
///
/// @param [in] score_json `Score`型のJSON
/// @param [in] frame_audio_query_json `FrameAudioQuery`型のJSON
///
/// @returns 成功時には ::VOICEVOX_RESULT_OK 、失敗時には ::VOICEVOX_RESULT_INVALID_SCORE_ERROR, ::VOICEVOX_RESULT_INVALID_FRAME_AUDIO_QUERY_ERROR, ::VOICEVOX_RESULT_INCOMPATIBLE_QUERIES_ERROR
///
/// \safety{
/// - `score_json`と`frame_audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
/// \orig-impl{voicevox_ensure_compatible}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_ensure_compatible(
    score_json: *const c_char,
    frame_audio_query_json: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);

    // SAFETY: The safety contract must be upheld by the caller.
    let score_json = unsafe { CStr::from_ptr(score_json) };
    let frame_audio_query_json = unsafe { CStr::from_ptr(frame_audio_query_json) };

    into_result_code_with_error((|| {
        let score = &Score::validate_json(score_json)?;
        let frame_audio_query = &FrameAudioQuery::validate_json(frame_audio_query_json)?;
        voicevox_core::ensure_compatible(score, frame_audio_query).map_err(Into::into)
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// signed 16-bit little endianのPCMデータからWAV形式のバイナリを生成する。
///
/// `pcm`がヌルならクラッシュする。
///
/// @param [in] pcm_length PCMデータのバイト長
/// @param [in] pcm PCMデータ。非ヌル
/// @param [in] sampling_rate サンプリングレート
/// @param [in] is_stereo ステレオかどうか
/// @param [out] output_wav_length 出力のバイト長
/// @param [out] output_wav 出力先
///
/// \safety{
/// - `pcm_length > 0`のとき、`pcm`は長さ`pcm_length`にわたって<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_wav_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_wav`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_wav_from_s16le}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_wav_from_s16le(
    pcm_length: usize,
    pcm: *const u8,
    sampling_rate: u32,
    is_stereo: bool,
    output_wav_length: NonNull<usize>,
    output_wav: NonNull<NonNull<u8>>,
) {
    init_logger_once(LibMode::Pub);
    if pcm.is_null() {
        panic!(
            "`pcm`は非ヌルのポインタでなくてはなりません{}",
            match pcm_length {
                0 =>
                    ": `pcm_length`が`0`のときは`voicevox_empty_bytes`か、\
                     適当な非ヌルのポインタを渡してください",
                _ => "",
            },
        );
    }
    // SAFETY:
    // - We have denied null.
    // - The safety contract must be upheld by the caller.
    let pcm = unsafe { std::slice::from_raw_parts(pcm, pcm_length) };
    let wav = voicevox_core::wav_from_s16le(pcm, sampling_rate, is_stereo);
    // SAFETY: The safety contract must be upheld by the caller.
    unsafe { U8_SLICE_OWNER.own_and_lend(wav, output_wav, output_wav_length) };
}

/// 音声モデルファイル。
///
/// VVMファイルと対応する。
/// <b>構築</b>(_construction_)は ::voicevox_voice_model_file_open で行い、<b>破棄</b>(_destruction_)は ::voicevox_voice_model_file_delete で行う。
///
/// \orig-impl{VoicevoxVoiceModelFile}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct VoicevoxVoiceModelFile {
    _padding: MaybeUninit<[u8; 1]>,
}

/// 音声モデルID。
///
/// ::VoicevoxSynthesizer はこのIDをキーとして、音声モデルの挿入・削除を行う。
///
/// 同じIDを持つ複数のVVMファイルがあるときは、ファイルとして新しい方を常に使うことが推奨される。[VOICEVOX/voicevox_vvm]で管理されているVVMでは、次の方針が取られている。
///
/// - VVMに含まれる声が変化せず、軽微な修正のみのときはIDを使い回してリリースする。
/// - VVMに含まれる声が明確に変化するかもしくは削除されるような実質的な変更のときは、新しいIDを割り振ってリリースする。
///
/// これ以外は未定であり、更なるルールについては[VOICEVOX/voicevox_vvm#19]で議論される予定。
///
/// \orig-impl{VoicevoxVoiceModelId}
///
/// [VOICEVOX/voicevox_vvm]: https://github.com/VOICEVOX/voicevox_vvm
/// [VOICEVOX/voicevox_vvm#19]: https://github.com/VOICEVOX/voicevox_vvm/issues/19
pub type VoicevoxVoiceModelId<'a> = &'a [u8; 16];

/// スタイルID。
///
/// VOICEVOXにおける、ある<i>キャラクター</i>のある<i>スタイル</i>を指す。
///
/// \orig-impl{VoicevoxStyleId}
pub type VoicevoxStyleId = u32;

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// VVMファイルを開く。
///
/// @param [in] path vvmファイルへのUTF-8のファイルパス
/// @param [out] out_model 構築先
///
/// @returns 結果コード
///
/// \safety{
/// - `path`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `out_model`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_voice_model_file_open}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_voice_model_file_open(
    path: *const c_char,
    out_model: NonNull<NonNull<VoicevoxVoiceModelFile>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let path = ensure_utf8(unsafe { CStr::from_ptr(path) })?;
        let model = VoicevoxVoiceModelFile::open(path)?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { out_model.write_unaligned(model) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxVoiceModelFile からIDを取得する。
///
/// @param [in] model 音声モデル
/// @param [out] output_voice_model_id 音声モデルID。詳細は ::VoicevoxVoiceModelId
///
/// \safety{
/// - `output_voice_model_id`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_voice_model_file_id}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_voice_model_file_id(
    model: *const VoicevoxVoiceModelFile,
    output_voice_model_id: NonNull<[u8; 16]>,
) {
    init_logger_once(LibMode::Pub);
    let id = model.body().id().0.into_bytes();
    unsafe { output_voice_model_id.write_unaligned(id) };
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxVoiceModelFile からメタ情報を取得する。
///
/// JSONの解放は ::voicevox_string_free で行う。
///
/// @param [in] model 音声モデル
///
/// @returns メタ情報のJSON文字列
///
/// \orig-impl{voicevox_voice_model_file_create_metas_json}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_voice_model_file_create_metas_json(
    model: *const VoicevoxVoiceModelFile,
) -> *mut c_char {
    init_logger_once(LibMode::Pub);
    C_STRING_DROP_CHECKER.whitelist(model.metas()).into_raw()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxVoiceModelFile から音声のサンプリングレートを取得する。
///
/// 将来的には[`StyleMeta`]が持つようになる予定。仕様は[VOICEVOX/voicevox_project#105]にて策定中。
///
/// [`StyleMeta`]: ../rust_api/voicevox_core/struct.StyleMeta.html
/// [VOICEVOX/voicevox_project#105]: https://github.com/VOICEVOX/voicevox_project/issues/105
///
/// @param [in] model 音声モデル
///
/// @returns サンプリングレート
///
/// \orig-impl{voicevox_voice_model_file_sampling_rate}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_voice_model_file_sampling_rate(
    model: *const VoicevoxVoiceModelFile,
) -> u32 {
    init_logger_once(LibMode::Pub);
    model.body().sampling_rate().get()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxVoiceModelFile を、所有しているファイルディスクリプタを閉じた上で<b>破棄</b>(_destruct_)する。ファイルの削除(_delete_)<b>ではない</b>。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] model 破棄対象。nullable
///
/// \no-orig-impl{voicevox_voice_model_file_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_voice_model_file_delete(model: *mut VoicevoxVoiceModelFile) {
    init_logger_once(LibMode::Pub);
    model.drop_body();
}

/// 音声シンセサイザ。
///
/// <b>構築</b>(_construction_)は ::voicevox_synthesizer_new で行い、<b>破棄</b>(_destruction_)は ::voicevox_synthesizer_delete で行う。
///
/// \orig-impl{VoicevoxSynthesizer}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct VoicevoxSynthesizer {
    _padding: MaybeUninit<[u8; 1]>,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxSynthesizer を<b>構築</b>(_construct_)する。
///
/// @param [in] onnxruntime
/// @param [in] open_jtalk Open JTalkのオブジェクト
/// @param [in] options オプション
/// @param [out] out_synthesizer 構築先
///
/// @returns 結果コード
///
/// \safety{
/// - `onnxruntime`は ::voicevox_onnxruntime_load_once または ::voicevox_onnxruntime_init_once で得たものでなければならない。
/// - `out_synthesizer`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_new}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_new(
    onnxruntime: &'static VoicevoxOnnxruntime,
    open_jtalk: *const OpenJtalkRc,
    options: VoicevoxInitializeOptions,
    out_synthesizer: NonNull<NonNull<VoicevoxSynthesizer>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let synthesizer = VoicevoxSynthesizer::new(onnxruntime, open_jtalk, options)?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { out_synthesizer.write_unaligned(synthesizer) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxSynthesizer を<b>破棄</b>(_destruct_)する。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] synthesizer 破棄対象。nullable
///
/// \no-orig-impl{voicevox_synthesizer_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_delete(synthesizer: *mut VoicevoxSynthesizer) {
    init_logger_once(LibMode::Pub);
    synthesizer.drop_body();
}

/// ::voicevox_synthesizer_load_voice_model のオプション。
///
/// \no-orig-impl{VoicevoxLoadVoiceModelOptions}
#[repr(C)]
pub struct VoicevoxLoadVoiceModelOptions {
    /// 同じIDの ::VoicevoxVoiceModelFile が既に読み込まれていたときのふるまい
    on_existing: VoicevoxOnExistingVoiceModelId,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトの `voicevox_synthesizer_load_voice_model` のオプションを生成する
/// @return デフォルト値が設定された `voicevox_synthesizer_load_voice_model` のオプション
///
/// \no-orig-impl{voicevox_make_default_load_voice_model_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_load_voice_model_options() -> VoicevoxLoadVoiceModelOptions
{
    init_logger_once(LibMode::Pub);
    VoicevoxLoadVoiceModelOptions::default()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 音声モデルを読み込む。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] model 音声モデル
/// @param [in] options オプション
///
/// @returns 結果コード
///
/// \orig-impl{voicevox_synthesizer_load_voice_model}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_load_voice_model(
    synthesizer: *const VoicevoxSynthesizer,
    model: *const VoicevoxVoiceModelFile,
    options: VoicevoxLoadVoiceModelOptions,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let VoicevoxLoadVoiceModelOptions { on_existing } = options;
    into_result_code_with_error(synthesizer.load_voice_model(&model.body(), on_existing.into()))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 指定された音声モデルを ::VoicevoxSynthesizer から取り除く。
///
/// 音声モデルを取り除くことでメモリが解放される。ただし以下の条件を満たす場合、満たさなくなるまでメモリは解放されない。
///
/// - 指定された音声モデルを使った処理が実行中。
/// - 指定された音声モデルを使った ::VoicevoxSynthesisStream が存在している。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] model_id 音声モデルID
///
/// @returns 結果コード。エラーは
///          \ref VOICEVOX_RESULT_MODEL_NOT_FOUND_ERROR
///
/// \safety{
/// - `model_id`は<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_unload_voice_model}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_unload_voice_model(
    synthesizer: *const VoicevoxSynthesizer,
    model_id: VoicevoxVoiceModelId<'_>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let model_id = model_id.to_model_id();
    into_result_code_with_error(synthesizer.unload_voice_model(model_id).map_err(Into::into))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxOnnxruntime のインスタンスを得る。
///
/// @param [in] synthesizer 音声シンセサイザ
///
/// @returns ::VoicevoxOnnxruntime のインスタンス
///
/// \orig-impl{voicevox_synthesizer_get_onnxruntime}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_get_onnxruntime(
    synthesizer: *const VoicevoxSynthesizer,
) -> &'static VoicevoxOnnxruntime {
    synthesizer.onnxruntime()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ハードウェアアクセラレーションがGPUモードか判定する。
///
/// @param [in] synthesizer 音声シンセサイザ
///
/// @returns GPUモードかどうか
///
/// \orig-impl{voicevox_synthesizer_is_gpu_mode}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_is_gpu_mode(
    synthesizer: *const VoicevoxSynthesizer,
) -> bool {
    init_logger_once(LibMode::Pub);
    synthesizer.body().is_gpu_mode()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 指定したIDの音声モデルが読み込まれているか判定する。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] model_id 音声モデルID
///
/// @returns モデルが読み込まれているかどうか
///
/// \safety{
/// - `model_id`は<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_is_loaded_voice_model}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_is_loaded_voice_model(
    synthesizer: *const VoicevoxSynthesizer,
    model_id: VoicevoxVoiceModelId<'_>,
) -> bool {
    init_logger_once(LibMode::Pub);
    let model_id = model_id.to_model_id();
    synthesizer.body().is_loaded_voice_model(model_id)
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 今読み込んでいる音声モデルのメタ情報を、JSONで取得する。
///
/// JSONの解放は ::voicevox_string_free で行う。
///
/// @param [in] synthesizer 音声シンセサイザ
///
/// @return メタ情報のJSON文字列
///
/// \orig-impl{voicevox_synthesizer_create_metas_json}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesizer_create_metas_json(
    synthesizer: *const VoicevoxSynthesizer,
) -> *mut c_char {
    init_logger_once(LibMode::Pub);
    let metas = synthesizer.metas();
    C_STRING_DROP_CHECKER.whitelist(metas).into_raw()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ONNX Runtimeとして利用可能なデバイスの情報を、JSONで取得する。
///
/// JSONの解放は ::voicevox_string_free で行う。
///
/// あくまでONNX Runtimeが対応しているデバイスの情報であることに注意。GPUが使える環境ではなかったとしても`cuda`や`dml`、`migraphx`は`true`を示しうる。
///
/// @param [in] onnxruntime
/// @param [out] output_supported_devices_json サポートデバイス情報のJSON文字列
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// char *supported_devices;
/// VoicevoxResultCode result = voicevox_onnxruntime_create_supported_devices_json(onnxruntime, &supported_devices);
/// ```
/// }
///
/// \safety{
/// - `onnxruntime`は ::voicevox_onnxruntime_load_once または ::voicevox_onnxruntime_init_once で得たものでなければならない。
/// - `output_supported_devices_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_onnxruntime_create_supported_devices_json}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_onnxruntime_create_supported_devices_json(
    onnxruntime: &'static VoicevoxOnnxruntime,
    output_supported_devices_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let supported_devices = CString::new(onnxruntime.0.supported_devices()?.to_json()).unwrap();
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_supported_devices_json.write_unaligned(
                C_STRING_DROP_CHECKER
                    .whitelist(supported_devices)
                    .into_raw(),
            );
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AquesTalk風記法から、AudioQueryをJSONとして生成する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] kana AquesTalk風記法
/// @param [in] style_id スタイルID
/// @param [out] output_audio_query_json 生成先
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// char *audio_query;
/// voicevox_synthesizer_create_audio_query_from_kana(synthesizer, "コンニチワ'",
///                                                   2, // "四国めたん (ノーマル)"
///                                                   &audio_query);
/// ```
/// }
///
/// \safety{
/// - `kana`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_audio_query_from_kana}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_audio_query_from_kana(
    synthesizer: *const VoicevoxSynthesizer,
    kana: *const c_char,
    style_id: VoicevoxStyleId,
    output_audio_query_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let kana = unsafe { CStr::from_ptr(kana) };
        let kana = ensure_utf8(kana)?;

        let audio_query = synthesizer
            .body()
            .create_audio_query_from_kana(kana, StyleId::new(style_id))?;
        let audio_query = CString::new(audio_query_model_to_json(&audio_query))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_audio_query_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(audio_query).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 日本語テキストから、AudioQueryをJSONとして生成する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// ::voicevox_synthesizer_create_accent_phrases と ::voicevox_audio_query_create_from_accent_phrases
/// が一体になったショートハンド。詳細は[テキスト音声合成の流れ]を参照。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] text UTF-8の日本語テキスト
/// @param [in] style_id スタイルID
/// @param [out] output_audio_query_json 生成先
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// char *audio_query;
/// voicevox_synthesizer_create_audio_query(synthesizer, "こんにちは",
///                                         2, // "四国めたん (ノーマル)"
///                                         &audio_query);
/// ```
/// }
///
/// \safety{
/// - `text`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_audio_query}
///
/// [テキスト音声合成の流れ]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_audio_query(
    synthesizer: *const VoicevoxSynthesizer,
    text: *const c_char,
    style_id: VoicevoxStyleId,
    output_audio_query_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let text = unsafe { CStr::from_ptr(text) };
        let text = ensure_utf8(text)?;

        let audio_query = synthesizer
            .body()
            .create_audio_query(text, StyleId::new(style_id))?;
        let audio_query = CString::new(audio_query_model_to_json(&audio_query))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_audio_query_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(audio_query).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AquesTalk風記法から、AccentPhrase (アクセント句)の配列をJSON形式で生成する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] kana AquesTalk風記法
/// @param [in] style_id スタイルID
/// @param [out] output_accent_phrases_json 生成先
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// char *accent_phrases;
/// voicevox_synthesizer_create_accent_phrases_from_kana(
///     synthesizer, "コンニチワ'",
///     2, // "四国めたん (ノーマル)"
///     &accent_phrases);
/// ```
/// }
///
/// \safety{
/// - `kana`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_accent_phrases_from_kana}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_accent_phrases_from_kana(
    synthesizer: *const VoicevoxSynthesizer,
    kana: *const c_char,
    style_id: VoicevoxStyleId,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let kana = ensure_utf8(unsafe { CStr::from_ptr(kana) })?;
        let accent_phrases = synthesizer
            .body()
            .create_accent_phrases_from_kana(kana, StyleId::new(style_id))?;
        let accent_phrases = CString::new(accent_phrases_to_json(&accent_phrases))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 日本語テキストから、AccentPhrase (アクセント句)の配列をJSON形式で生成する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// ::voicevox_open_jtalk_rc_analyze と ::voicevox_synthesizer_replace_mora_data
/// が一体になったショートハンド。詳細は[テキスト音声合成の流れ]を参照。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] text UTF-8の日本語テキスト
/// @param [in] style_id スタイルID
/// @param [out] output_accent_phrases_json 生成先
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// char *accent_phrases;
/// voicevox_synthesizer_create_accent_phrases(synthesizer, "こんにちは",
///                                            2, // "四国めたん (ノーマル)"
///                                            &accent_phrases);
/// ```
/// }
///
/// \safety{
/// - `text`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_accent_phrases}
///
/// [テキスト音声合成の流れ]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_accent_phrases(
    synthesizer: *const VoicevoxSynthesizer,
    text: *const c_char,
    style_id: VoicevoxStyleId,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let text = ensure_utf8(unsafe { CStr::from_ptr(text) })?;
        let accent_phrases = synthesizer
            .body()
            .create_accent_phrases(text, StyleId::new(style_id))?;
        let accent_phrases = CString::new(accent_phrases_to_json(&accent_phrases))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AccentPhraseの配列の音高・音素長を、特定の声で生成しなおす。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// ::voicevox_synthesizer_replace_phoneme_length と ::voicevox_synthesizer_replace_mora_pitch
/// が一体になったショートハンド。詳細は[テキスト音声合成の流れ]を参照。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] accent_phrases_json AccentPhraseの配列のJSON文字列
/// @param [in] style_id スタイルID
/// @param [out] output_accent_phrases_json 生成先
///
/// @returns 結果コード
///
/// \safety{
/// - `accent_phrases_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_replace_mora_data}
///
/// [テキスト音声合成の流れ]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_replace_mora_data(
    synthesizer: *const VoicevoxSynthesizer,
    accent_phrases_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let accent_phrases_json = unsafe { CStr::from_ptr(accent_phrases_json) };
        let accent_phrases = Vec::<AccentPhrase>::validate_json(accent_phrases_json)?;
        let accent_phrases = synthesizer
            .body()
            .replace_mora_data(&accent_phrases, StyleId::new(style_id))?;
        let accent_phrases = CString::new(accent_phrases_to_json(&accent_phrases))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AccentPhraseの配列の音素長を、特定の声で生成しなおす。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] accent_phrases_json AccentPhraseの配列のJSON文字列
/// @param [in] style_id スタイルID
/// @param [out] output_accent_phrases_json 生成先
///
/// @returns 結果コード
///
/// \safety{
/// - `accent_phrases_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_replace_phoneme_length}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_replace_phoneme_length(
    synthesizer: *const VoicevoxSynthesizer,
    accent_phrases_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let accent_phrases_json = unsafe { CStr::from_ptr(accent_phrases_json) };
        let accent_phrases = Vec::<AccentPhrase>::validate_json(accent_phrases_json)?;
        let accent_phrases = synthesizer
            .body()
            .replace_phoneme_length(&accent_phrases, StyleId::new(style_id))?;
        let accent_phrases = CString::new(accent_phrases_to_json(&accent_phrases))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AccentPhraseの配列の音高を、特定の声で生成しなおす。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] accent_phrases_json AccentPhraseの配列のJSON文字列
/// @param [in] style_id スタイルID
/// @param [out] output_accent_phrases_json 生成先
///
/// @returns 結果コード
///
/// \safety{
/// - `accent_phrases_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_replace_mora_pitch}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_replace_mora_pitch(
    synthesizer: *const VoicevoxSynthesizer,
    accent_phrases_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_accent_phrases_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let accent_phrases_json = unsafe { CStr::from_ptr(accent_phrases_json) };
        let accent_phrases = Vec::<AccentPhrase>::validate_json(accent_phrases_json)?;
        let accent_phrases = synthesizer
            .body()
            .replace_mora_pitch(&accent_phrases, StyleId::new(style_id))?;
        let accent_phrases = CString::new(accent_phrases_to_json(&accent_phrases))
            .expect("should not contain '\\0'");
        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_accent_phrases_json
                .write_unaligned(C_STRING_DROP_CHECKER.whitelist(accent_phrases).into_raw());
        }
        Ok(())
    })())
}

/// ::voicevox_synthesizer_synthesis のオプション。
///
/// \no-orig-impl{VoicevoxSynthesisOptions}
#[repr(C)]
pub struct VoicevoxSynthesisOptions {
    /// 疑問文の調整を有効にする
    enable_interrogative_upspeak: bool,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトの `voicevox_synthesizer_synthesis` のオプションを生成する
/// @return デフォルト値が設定された `voicevox_synthesizer_synthesis` のオプション
///
/// \no-orig-impl{voicevox_make_default_synthesis_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_synthesis_options() -> VoicevoxSynthesisOptions {
    init_logger_once(LibMode::Pub);
    VoicevoxSynthesisOptions::default()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AudioQueryから音声合成を行う。
///
/// 生成したWAVデータを解放するには ::voicevox_bytes_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] audio_query_json AudioQueryのJSON文字列
/// @param [in] style_id スタイルID
/// @param [in] options オプション
/// @param [out] output_wav_length 出力のバイト長
/// @param [out] output_wav 出力先
///
/// @returns 結果コード
///
/// \safety{
/// - `audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_wav_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_wav`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_synthesis}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_synthesis(
    synthesizer: *const VoicevoxSynthesizer,
    audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    options: VoicevoxSynthesisOptions,
    output_wav_length: NonNull<usize>,
    output_wav: NonNull<NonNull<u8>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let audio_query_json = unsafe { CStr::from_ptr(audio_query_json) };
        let audio_query = ValidateJson::validate_json(audio_query_json)?;
        let VoicevoxSynthesisOptions {
            enable_interrogative_upspeak,
        } = options;
        let wav = synthesizer
            .body()
            .synthesis(&audio_query, StyleId::new(style_id))
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .perform()?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { U8_SLICE_OWNER.own_and_lend(wav, output_wav, output_wav_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AudioQueryから音声合成用の中間表現を<b>構築</b>(_construct_)する。
///
/// 生成した中間表現を解放するには ::voicevox_audio_feature_delete を使う。
///
/// `audio_query_json`で指定した`AudioQuery`の`outputSamplingRate`が`24000`以外の値の場合`WARN`レベルのログを出す。
/// ::voicevox_synthesizer_render
/// は`outputSamplingRate`に従って音声をリサンプルするが、リサンプルされた区間をつなぎ合わせると音が途切れることがある。次の破壊的変更リリースから`outputSamplingRate`を無視するようになる予定。
///
/// リサンプリングをしながらストリーミング音声合成を行いたいときは
/// ::voicevox_synthesizer_streaming_synthesis を使うこと。
///
/// > [!WARNING]
/// > ストリーミング音声合成には他にもいくつか注意事項がある。ユーザーガイドの[ストリーミング音声合成]を参照。
///
/// [ストリーミング音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/usage.md#ストリーミング音声合成
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] audio_query_json AudioQueryのJSON文字列
/// @param [in] style_id スタイルID
/// @param [in] options オプション
/// @param [out] out_audio_feature 構築先
///
/// @returns 結果コード
///
/// \safety{
/// - `audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `out_audio_feature`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_audio_feature}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_audio_feature(
    synthesizer: *const VoicevoxSynthesizer,
    audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    options: VoicevoxSynthesisOptions,
    out_audio_feature: NonNull<NonNull<VoicevoxAudioFeature>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let audio_query_json = unsafe { CStr::from_ptr(audio_query_json) };
        let audio_query = ValidateJson::validate_json(audio_query_json)?;
        let VoicevoxSynthesisOptions {
            enable_interrogative_upspeak,
        } = options;
        let audio_feature = synthesizer
            .body()
            .create_audio_feature(&audio_query, StyleId::new(style_id))
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .perform()?;
        let audio_feature = <VoicevoxAudioFeature as CApiObject>::new(audio_feature);
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { out_audio_feature.write_unaligned(audio_feature) };
        Ok(())
    })())
}

/// 音声合成用の中間表現。
///
/// <b>構築</b>(_construction_)は ::voicevox_synthesizer_create_audio_feature で行い、<b>破棄</b>(_destruction_)は ::voicevox_audio_feature_delete で行う。
///
/// \orig-impl{VoicevoxAudioFeature}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct VoicevoxAudioFeature {
    _padding: MaybeUninit<[u8; 1]>,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxAudioFeature の総フレーム数を取得する。
///
/// この ::VoicevoxAudioFeature
/// を生成するときに用いた`AudioQuery`について、生成時と同じ疑問文の語尾上昇設定で
/// ::voicevox_audio_query_frame_length により算出した値に等しい。
///
/// @param [in] audio_feature 音声合成用の中間表現
///
/// @returns 総フレーム数
///
/// \orig-impl{voicevox_audio_feature_len}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_audio_feature_len(audio_feature: *const VoicevoxAudioFeature) -> usize {
    init_logger_once(LibMode::Pub);
    audio_feature.len()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::voicevox_audio_feature_len で取得する長さが`0`かどうか。
///
/// @param [in] audio_feature 音声合成用の中間表現
///
/// @returns 長さが`0`なら`true`、それ以外は`false`
///
/// \orig-impl{voicevox_audio_feature_is_empty}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_audio_feature_is_empty(
    audio_feature: *const VoicevoxAudioFeature,
) -> bool {
    init_logger_once(LibMode::Pub);
    audio_feature.is_empty()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 指定された範囲に対応した ::VoicevoxAudioFeatureSlice を返す。
///
/// `audio_feature`は複製されずにそのまま構造体に入る。解放は不要。
///
/// @param [in] audio_feature
/// @param [in] start_inclusive 開始フレーム番号
/// @param [in] end 終了フレーム番号
/// @param [in] end_is_inclusive `end`を含むかどうか
/// @param [in] clamp
/// @param [in] allow_start_exceeds_end
/// @param [out] output スライスの出力先
///
/// @returns 結果コード。エラーは
///          \ref VOICEVOX_RESULT_START_OUT_OF_BOUNDS_ERROR
///          、\ref VOICEVOX_RESULT_END_OUT_OF_BOUNDS_ERROR
///          、または \ref VOICEVOX_RESULT_START_EXCEEDS_END_ERROR
///
/// \safety{
/// - `output`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_feature_slice}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_feature_slice(
    audio_feature: *const VoicevoxAudioFeature,
    start_inclusive: usize,
    end: usize,
    end_is_inclusive: bool,
    clamp: bool,
    allow_start_exceeds_end: bool,
    output: NonNull<VoicevoxAudioFeatureSlice>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let slice = audio_feature.slice(
            start_inclusive,
            end,
            end_is_inclusive,
            clamp,
            allow_start_exceeds_end,
        )?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output.write_unaligned(slice) };
        Ok(())
    })())
}

/// ある ::VoicevoxAudioFeature 上の区間。
///
/// この構造体は、`audio_feature`を破棄するかフィールドを編集したときのみ不正な状態になる。
///
/// \orig-impl{VoicevoxAudioFeatureSlice}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct VoicevoxAudioFeatureSlice {
    /// 元の ::VoicevoxAudioFeature 。
    ///
    /// \orig-impl{VoicevoxAudioFeatureSlice::audio_feature}
    audio_feature: *const VoicevoxAudioFeature,
    /// この ::VoicevoxAudioFeatureSlice の始端が、元の ::VoicevoxAudioFeature のどの箇所にあたるか。
    ///
    /// \orig-impl{VoicevoxAudioFeatureSlice::start_offset}
    start_offset: usize,
    end: usize,
    end_is_inclusive: bool,
    clamp: bool,
    allow_start_exceeds_end: bool,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられた ::VoicevoxAudioFeature の全体を表す ::VoicevoxAudioFeatureSlice を返す。
///
/// `audio_feature`は複製されずにそのまま構造体に入る。解放は不要。
///
/// \orig-impl{voicevox_audio_feature_slice_new}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_audio_feature_slice_new(
    audio_feature: *const VoicevoxAudioFeature,
    clamp: bool,
    allow_start_exceeds_end: bool,
) -> VoicevoxAudioFeatureSlice {
    init_logger_once(LibMode::Pub);
    VoicevoxAudioFeatureSlice::new(audio_feature, clamp, allow_start_exceeds_end)
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxAudioFeatureSlice が持つフレーム数を返す。
///
/// @param [in] audio_feature_slice
/// @param [out] output フレーム数の出力先
///
/// @returns 結果コード。エラーは
///          \ref VOICEVOX_RESULT_START_OUT_OF_BOUNDS_ERROR
///          、\ref VOICEVOX_RESULT_END_OUT_OF_BOUNDS_ERROR
///          、または \ref VOICEVOX_RESULT_START_EXCEEDS_END_ERROR
///
/// \safety{
/// - `output`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_feature_slice_len}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_feature_slice_len(
    audio_feature_slice: VoicevoxAudioFeatureSlice,
    output: NonNull<usize>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let len = audio_feature_slice.len()?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output.write_unaligned(len) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::voicevox_audio_feature_slice_len で取得する長さが`0`かどうかを返す。
///
/// @param [in] audio_feature_slice
/// @param [out] output 長さが`0`かどうかの出力先
///
/// @returns 結果コード。エラーは
///          \ref VOICEVOX_RESULT_START_OUT_OF_BOUNDS_ERROR
///          、\ref VOICEVOX_RESULT_END_OUT_OF_BOUNDS_ERROR
///          、または \ref VOICEVOX_RESULT_START_EXCEEDS_END_ERROR
///
/// \safety{
/// - `output`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_feature_slice_is_empty}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_feature_slice_is_empty(
    audio_feature_slice: VoicevoxAudioFeatureSlice,
    output: NonNull<bool>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let is_empty = audio_feature_slice.is_empty()?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output.write_unaligned(is_empty) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 与えられた ::VoicevoxAudioFeatureSlice のサブスライスを返す。
///
/// `audio_feature_slice.audio_feature`は複製されずにそのまま構造体に入る。解放は不要。
///
/// @param [in] audio_feature_slice
/// @param [in] start_inclusive 開始フレーム番号
/// @param [in] end 終了フレーム番号
/// @param [in] end_is_inclusive `end`を含むかどうか
/// @param [in] clamp
/// @param [in] allow_start_exceeds_end
/// @param [out] output サブスライスの出力先
///
/// @returns 結果コード。エラーは
///          \ref VOICEVOX_RESULT_START_OUT_OF_BOUNDS_ERROR
///          、\ref VOICEVOX_RESULT_END_OUT_OF_BOUNDS_ERROR
///          、または \ref VOICEVOX_RESULT_START_EXCEEDS_END_ERROR
///
/// \safety{
/// - `output`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_audio_feature_slice_slice}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_audio_feature_slice_slice(
    audio_feature_slice: VoicevoxAudioFeatureSlice,
    start_inclusive: usize,
    end: usize,
    end_is_inclusive: bool,
    clamp: bool,
    allow_start_exceeds_end: bool,
    output: NonNull<VoicevoxAudioFeatureSlice>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let new_slice = audio_feature_slice.slice(
            start_inclusive,
            end,
            end_is_inclusive,
            clamp,
            allow_start_exceeds_end,
        )?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output.write_unaligned(new_slice) };
        Ok(())
    })())
}

// FIXME: voicevox_bytes_freeをvoicevox_bytes_freeに改名
// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxAudioFeatureSlice から、16bit PCMで音声波形を生成する。
///
/// ::voicevox_synthesizer_create_audio_feature の説明の通り、現時点では`AudioQuery`の`outputSamplingRate`に合わせて出力をリサンプルする。ただし次の破壊的変更リリースから`outputSamplingRate`を無視するようになる予定。
///
/// 生成されたPCMデータが`0`バイトのとき、`output_pcm_length`には`0`が、`output_pcm`には ::voicevox_empty_bytes が書き込まれる。
///
/// 生成した`1`バイト以上のPCMデータを解放するには ::voicevox_bytes_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] audio_feature_slice 音声合成用の中間表現
/// @param [out] output_pcm_length 出力のバイト長
/// @param [out] output_pcm 出力先
///
/// @returns 結果コード
///
/// \safety{
/// - `output_pcm_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_pcm`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_render}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_render(
    synthesizer: *const VoicevoxSynthesizer,
    audio_feature_slice: VoicevoxAudioFeatureSlice,
    output_pcm_length: NonNull<usize>,
    output_pcm: NonNull<NonNull<u8>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let pcm = audio_feature_slice.with_rust_api(|audio_feature_slice| {
            synthesizer
                .body()
                .render(audio_feature_slice)
                .map_err(Into::into)
        })?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { U8_SLICE_OWNER.own_and_lend(pcm, output_pcm, output_pcm_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxAudioFeature を<b>破棄</b>(_destruct_)する。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] audio_feature 破棄対象。nullable
///
/// \no-orig-impl{voicevox_audio_feature_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_audio_feature_delete(audio_feature: *mut VoicevoxAudioFeature) {
    init_logger_once(LibMode::Pub);
    audio_feature.drop_body();
}

/// ::voicevox_synthesizer_streaming_synthesis のオプション。
///
/// \no-orig-impl{VoicevoxStreamingSynthesisOptions}
#[repr(C)]
pub struct VoicevoxStreamingSynthesisOptions {
    /// 音声の開始位置。単位は秒。
    ///
    /// `start_offset * VOICEVOX_FRAME_RATE`は`0.0`以上総フレーム数以下でなければならない。ここで総フレーム数は
    /// ::voicevox_audio_query_frame_length で得られる値。`enable_interrogative_upspeak`により変わることに注意。
    ///
    /// デフォルトは`0.0`。
    start_offset: f64,
    /// 一度に合成する音声の長さ。単位は秒。
    ///
    /// `segment_length * VOICEVOX_FRAME_RATE`は`0.5`を超えていなければならない。
    ///
    /// デフォルトは`0.3`。
    segment_length: f64,
    /// 疑問文の調整を有効にするかどうか。
    ///
    /// 具体的には、[Rust APIの`AccentPhrase::is_interrogative`]を考慮するかどうか。
    ///
    /// デフォルトは`true`。
    ///
    /// [Rust APIの`AccentPhrase::is_interrogative`]: ../rust_api/voicevox_core/struct.AccentPhrase.html#structfield.is_interrogative
    enable_interrogative_upspeak: bool,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::voicevox_synthesizer_streaming_synthesis のデフォルトのオプションを生成する。
///
/// @returns デフォルト値が設定された ::VoicevoxStreamingSynthesisOptions
///
/// \no-orig-impl{voicevox_make_default_streaming_synthesis_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_streaming_synthesis_options()
-> VoicevoxStreamingSynthesisOptions {
    init_logger_once(LibMode::Pub);
    Default::default()
}

/// 音声合成を都度行うことで、WAVデータを分割して返すストリーム。
///
/// <b>構築</b>(_construction_)は ::voicevox_synthesizer_streaming_synthesis
/// で行い、<b>破棄</b>(_destruction_)は ::voicevox_synthesis_stream_delete で行う。
///
/// \orig-impl{VoicevoxSynthesisStream}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct VoicevoxSynthesisStream {
    _padding: MaybeUninit<[u8; 1]>,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AudioQueryからストリーミング音声合成を行う。
///
/// > [!WARNING]
/// > ストリーミング音声合成にはいくつか注意事項がある。ユーザーガイドの[ストリーミング音声合成]を参照。
///
/// [ストリーミング音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/usage.md#ストリーミング音声合成
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] audio_query_json AudioQueryのJSON文字列
/// @param [in] style_id スタイルID
/// @param [in] options オプション
/// @param [out] out_stream 構築先
///
/// @returns 結果コード。開始位置が範囲外の場合は \ref VOICEVOX_RESULT_START_OFFSET_OUT_OF_BOUNDS_ERROR 、
///          区間長が短すぎる場合は \ref VOICEVOX_RESULT_SEGMENT_LENGTH_TOO_SHORT_ERROR
///
/// \example{
/// 以下を参照。
///
/// - [Rust APIのコード例](../rust_api/voicevox_core/blocking/struct.Synthesizer.html#method.streaming_synthesis)
/// - [Python APIのコード例](../python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.streaming_synthesis)
/// }
///
/// \safety{
/// - `audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `out_stream`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_streaming_synthesis}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_streaming_synthesis(
    synthesizer: *const VoicevoxSynthesizer,
    audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    options: VoicevoxStreamingSynthesisOptions,
    out_stream: NonNull<NonNull<VoicevoxSynthesisStream>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let audio_query_json = unsafe { CStr::from_ptr(audio_query_json) };
        let audio_query = AudioQuery::validate_json(audio_query_json)?;
        let VoicevoxStreamingSynthesisOptions {
            start_offset,
            segment_length,
            enable_interrogative_upspeak,
        } = options;

        // `perform`は開始位置または区間長が不正な場合にパニックするため、先に検証する。
        let Saturating(frame_length) = audio_query
            .frame_length()
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .calculate();
        AudioSegmentation {
            start_offset_in_secs: start_offset,
            segment_length_in_secs: segment_length,
        }
        .validate(frame_length)
        .map_err(|err| match err {
            InvalidAudioSegmentationError::StartOffsetOutOfBounds { frame_length } => {
                CApiError::StartOffsetOutOfBounds {
                    start_offset,
                    frame_length,
                }
            }
            InvalidAudioSegmentationError::SegmentLengthTooShort => {
                CApiError::SegmentLengthTooShort { segment_length }
            }
        })?;

        let stream = synthesizer
            .body()
            .streaming_synthesis(&audio_query, StyleId::new(style_id))
            .start_offset(start_offset)
            .segment_length(segment_length)
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .perform()?
            .into_static();
        let stream = VoicevoxSynthesisStream::new(stream.into());
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { out_stream.write_unaligned(stream) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ストリームから次の要素を取得する。
///
/// 最初は必ず、WAVデータの先頭部分を示す44バイトのデータを返す。このときエラーが返されることはない。[Pythonの`wave`]のようなツールを利用すれば情報を読み取ることができる。音声をリアルタイムに再生するだけなら多くの場合この44バイトのデータは不要。
///
/// ２番目以降の要素からが`s16le`形式の音声波形。要素が要求されていない間は音声合成が行われない。そのため例えば再生バッファへの書き込みがスレッドを長時間ブロックする場合に、滞りなく音声合成し続けるためにFIFOキューなどを利用しなければならないことがある。このような対処を簡潔に行えるAPIを[#1467]で議論中。
///
/// [`AudioQuery::output_sampling_rate`]を低く調整することでダウンサンプルされる状態にしており、かつ
/// ::VoicevoxStreamingSynthesisOptions::segment_length
/// を極端に小さな値にしていた場合、`0`バイトの音声波形が得られることがある。このとき`output_chunk`には
/// ::voicevox_empty_bytes が書き込まれる。
///
/// `output_chunk`に書き込まれた`1`バイト以上の音声波形の解放は ::voicevox_bytes_free で行う。
///
/// ストリームの終端に達した後は、何度呼んでも`output_chunk_length`に`0`、`output_chunk`に`NULL`を書き込んで
/// \ref VOICEVOX_RESULT_OK
/// を返す。終端に達したかどうかは、`output_chunk`が`NULL`かどうかで判定すること。
///
/// [Pythonの`wave`]: https://docs.python.org/3/library/wave.html
/// [#1467]: https://github.com/VOICEVOX/voicevox_core/issues/1467
/// [`AudioQuery::output_sampling_rate`]: ../rust_api/voicevox_core/struct.AudioQuery.html#structfield.output_sampling_rate
///
/// @param [in] stream ストリーム
/// @param [out] output_chunk_length 要素のバイト長
/// @param [out] output_chunk 要素の出力先。終端では`NULL`
///
/// @returns 結果コード。推論に失敗した場合は \ref VOICEVOX_RESULT_RUN_MODEL_ERROR
///
/// \safety{
/// - `output_chunk_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_chunk`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesis_stream_next}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesis_stream_next(
    stream: *const VoicevoxSynthesisStream,
    output_chunk_length: NonNull<usize>,
    output_chunk: NonNull<*mut u8>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let stream = stream.body();
        let chunk = stream.lock().next().transpose()?;
        // SAFETY: The caller provides writable outputs. `NonNull<u8>` has the same layout as
        // `*mut u8`.
        unsafe {
            if let Some(chunk) = chunk {
                U8_SLICE_OWNER.own_and_lend(chunk, output_chunk.cast(), output_chunk_length);
            } else {
                output_chunk_length.write_unaligned(0);
                output_chunk.write_unaligned(ptr::null_mut());
            }
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxSynthesisStream を<b>破棄</b>(_destruct_)する。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] stream 破棄対象。nullable
///
/// \no-orig-impl{voicevox_synthesis_stream_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_synthesis_stream_delete(stream: *mut VoicevoxSynthesisStream) {
    init_logger_once(LibMode::Pub);
    stream.drop_body();
}

/// ::voicevox_synthesizer_tts のオプション。
///
/// \no-orig-impl{VoicevoxTtsOptions}
#[repr(C)]
pub struct VoicevoxTtsOptions {
    /// 疑問文の調整を有効にする
    enable_interrogative_upspeak: bool,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// デフォルトのテキスト音声合成オプションを生成する
/// @return テキスト音声合成オプション
///
/// \no-orig-impl{voicevox_make_default_tts_options}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_make_default_tts_options() -> VoicevoxTtsOptions {
    init_logger_once(LibMode::Pub);
    VoicevoxTtsOptions::default()
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// AquesTalk風記法から音声合成を行う。
///
/// 生成したWAVデータを解放するには ::voicevox_bytes_free を使う。
///
/// @param [in] synthesizer
/// @param [in] kana AquesTalk風記法
/// @param [in] style_id スタイルID
/// @param [in] options オプション
/// @param [out] output_wav_length 出力のバイト長
/// @param [out] output_wav 出力先
///
/// @returns 結果コード
///
/// \safety{
/// - `kana`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_wav_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_wav`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_tts_from_kana}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_tts_from_kana(
    synthesizer: *const VoicevoxSynthesizer,
    kana: *const c_char,
    style_id: VoicevoxStyleId,
    options: VoicevoxTtsOptions,
    output_wav_length: NonNull<usize>,
    output_wav: NonNull<NonNull<u8>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let kana = ensure_utf8(unsafe { CStr::from_ptr(kana) })?;
        let VoicevoxTtsOptions {
            enable_interrogative_upspeak,
        } = options;
        let output = synthesizer
            .body()
            .tts_from_kana(kana, StyleId::new(style_id))
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .perform()?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { U8_SLICE_OWNER.own_and_lend(output, output_wav, output_wav_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 日本語テキストから音声合成を行う。
///
/// 生成したWAVデータを解放するには ::voicevox_bytes_free を使う。
///
/// ::voicevox_synthesizer_create_audio_query と ::voicevox_synthesizer_synthesis
/// が一体になったショートハンド。詳細は[テキスト音声合成の流れ]を参照。
///
/// @param [in] synthesizer
/// @param [in] text UTF-8の日本語テキスト
/// @param [in] style_id スタイルID
/// @param [in] options オプション
/// @param [out] output_wav_length 出力のバイト長
/// @param [out] output_wav 出力先
///
/// @returns 結果コード
///
/// \safety{
/// - `text`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_wav_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_wav`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_tts}
///
/// [テキスト音声合成の流れ]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_tts(
    synthesizer: *const VoicevoxSynthesizer,
    text: *const c_char,
    style_id: VoicevoxStyleId,
    options: VoicevoxTtsOptions,
    output_wav_length: NonNull<usize>,
    output_wav: NonNull<NonNull<u8>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let text = ensure_utf8(unsafe { CStr::from_ptr(text) })?;
        let VoicevoxTtsOptions {
            enable_interrogative_upspeak,
        } = options;
        let output = synthesizer
            .body()
            .tts(text, StyleId::new(style_id))
            .enable_interrogative_upspeak(enable_interrogative_upspeak)
            .perform()?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { U8_SLICE_OWNER.own_and_lend(output, output_wav, output_wav_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 楽譜から歌唱音声合成用のクエリを作成する。
///
/// 詳細はユーザーガイド[歌唱音声合成]を参照。
///
/// [歌唱音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md
///
/// 生成したJSONを解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] score_json [`Score`型]を表すJSON
/// @param [in] style_id スタイルID
/// @param [out] output_frame_audio_query_json 生成先
///
/// [`Score`型]: ../rust_api/voicevox_core/struct.Score.html
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// const char *kScore =
///     "{"
///     "  \"notes\": [ "
///     "    { \"key\": null, \"frame_length\": 15, \"lyric\": \"\" },"
///     "    { \"key\": 60, \"frame_length\": 45, \"lyric\": \"ド\" },"
///     "    { \"key\": 62, \"frame_length\": 45, \"lyric\": \"レ\" },"
///     "    { \"key\": 64, \"frame_length\": 45, \"lyric\": \"ミ\" },"
///     "    { \"key\": null, \"frame_length\": 15, \"lyric\": \"\" }"
///     "  ]"
///     "}";
/// const VoicevoxStyleId kSingingTeacher = 6000;
///
/// char *frame_audio_query;
/// const VoicevoxResultCode result =
///     voicevox_synthesizer_create_sing_frame_audio_query(
///         synthesizer, kScore, kSingingTeacher, &frame_audio_query);
/// ```
/// }
///
/// \safety{
/// - `score_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_frame_audio_query_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_sing_frame_audio_query}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_sing_frame_audio_query(
    synthesizer: *const VoicevoxSynthesizer,
    score_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_frame_audio_query_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let score_json = unsafe { CStr::from_ptr(score_json) };

        let score = &Score::validate_json(score_json)?;

        let frame_audio_query = synthesizer
            .body()
            .create_sing_frame_audio_query(score, StyleId::new(style_id))?
            .to_c_json();

        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_frame_audio_query_json.write_unaligned(
                C_STRING_DROP_CHECKER
                    .whitelist(frame_audio_query)
                    .into_raw(),
            );
        }
        Ok(())
    })())
}

// TODO: json-cを活用したexaampleを書く
// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 楽譜と歌唱音声合成用のクエリから、フレームごとの基本周波数を生成する。
///
/// 詳細はユーザーガイド[歌唱音声合成]を参照。
///
/// [歌唱音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md
///
/// 生成したJSONを解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] score_json [`Score`型]を表すJSON
/// @param [in] frame_audio_query_json [`FrameAudioQuery`型]を表すJSON
/// @param [in] style_id スタイルID
/// @param [out] output_f0_json 生成先
///
/// [`Score`型]: ../rust_api/voicevox_core/struct.Score.html
/// [`FrameAudioQuery`型]: ../rust_api/voicevox_core/struct.FrameAudioQuery.html
///
/// @returns 結果コード
///
/// \safety{
/// - `score_json`と`frame_audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_f0_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_sing_frame_f0}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_sing_frame_f0(
    synthesizer: *const VoicevoxSynthesizer,
    score_json: *const c_char,
    frame_audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_f0_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let score_json = unsafe { CStr::from_ptr(score_json) };
        let frame_audio_query_json = unsafe { CStr::from_ptr(frame_audio_query_json) };

        let score = &Score::validate_json(score_json)?;
        let frame_audio_query = &FrameAudioQuery::validate_json(frame_audio_query_json)?;

        let f0 = synthesizer
            .body()
            .create_sing_frame_f0(score, frame_audio_query, StyleId::new(style_id))?
            .to_c_json();

        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_f0_json.write_unaligned(C_STRING_DROP_CHECKER.whitelist(f0).into_raw());
        }
        Ok(())
    })())
}

// TODO: json-cを活用したexaampleを書く
// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 楽譜と歌唱音声合成用のクエリから、フレームごとの音量を生成する。
///
/// 詳細はユーザーガイド[歌唱音声合成]を参照。
///
/// [歌唱音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md
///
/// 生成したJSONを解放するには ::voicevox_string_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] score_json [`Score`型]を表すJSON
/// @param [in] frame_audio_query_json [`FrameAudioQuery`型]を表すJSON
/// @param [in] style_id スタイルID
/// @param [out] output_volume_json 生成先
///
/// [`Score`型]: ../rust_api/voicevox_core/struct.Score.html
/// [`FrameAudioQuery`型]: ../rust_api/voicevox_core/struct.FrameAudioQuery.html
///
/// @returns 結果コード
///
/// \safety{
/// - `score_json`と`frame_audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_volume_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_create_sing_frame_volume}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_create_sing_frame_volume(
    synthesizer: *const VoicevoxSynthesizer,
    score_json: *const c_char,
    frame_audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_volume_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let score_json = unsafe { CStr::from_ptr(score_json) };
        let score = &Score::validate_json(score_json)?;

        // SAFETY: The safety contract must be upheld by the caller.
        let frame_audio_query_json = unsafe { CStr::from_ptr(frame_audio_query_json) };
        let frame_audio_query = &FrameAudioQuery::validate_json(frame_audio_query_json)?;

        let volume = synthesizer
            .body()
            .create_sing_frame_volume(score, frame_audio_query, StyleId::new(style_id))?
            .to_c_json();

        unsafe {
            // SAFETY: The safety contract must be upheld by the caller.
            output_volume_json.write_unaligned(C_STRING_DROP_CHECKER.whitelist(volume).into_raw());
        }
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 歌唱音声合成を行う。
///
/// 詳細はユーザーガイド[歌唱音声合成]を参照。
///
/// [歌唱音声合成]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md
///
/// 生成したWAVデータを解放するには ::voicevox_bytes_free を使う。
///
/// @param [in] synthesizer 音声シンセサイザ
/// @param [in] frame_audio_query_json [`FrameAudioQuery`型]を表すJSON
/// @param [in] style_id スタイルID
/// @param [out] output_wav_length 出力のバイト長
/// @param [out] output_wav 出力先
///
/// [`FrameAudioQuery`型]: ../rust_api/voicevox_core/struct.FrameAudioQuery.html
///
/// @returns 結果コード
///
/// \example{
/// ```c
/// const VoicevoxStyleId kSinger = 3000;
///
/// uint8_t *wav;
/// size_t wav_length;
/// const VoicevoxResultCode result = voicevox_synthesizer_frame_synthesis(
///     synthesizer, frame_audio_query, kSinger, &wav_length, &wav);
/// ```
/// }
///
/// \safety{
/// - `frame_audio_query_json`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_wav_length`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// - `output_wav`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_synthesizer_frame_synthesis}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_synthesizer_frame_synthesis(
    synthesizer: *const VoicevoxSynthesizer,
    frame_audio_query_json: *const c_char,
    style_id: VoicevoxStyleId,
    output_wav_length: NonNull<usize>,
    output_wav: NonNull<NonNull<u8>>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let frame_audio_query_json = unsafe { CStr::from_ptr(frame_audio_query_json) };
        let frame_audio_query = &FrameAudioQuery::validate_json(frame_audio_query_json)?;

        let output = synthesizer
            .body()
            .frame_synthesis(frame_audio_query, StyleId::new(style_id))
            .perform()?;

        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { U8_SLICE_OWNER.own_and_lend(output, output_wav, output_wav_length) };
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 文字列を解放する。
///
/// @param [in] string 解放する文字列。nullable
///
/// \safety{
/// - `string`がヌルポインタでないならば、以下のAPIで得られたポインタでなくてはいけない。
///     - ::voicevox_audio_query_create_from_accent_phrases
///     - ::voicevox_onnxruntime_create_supported_devices_json
///     - ::voicevox_voice_model_file_create_metas_json
///     - ::voicevox_open_jtalk_rc_analyze
///     - ::voicevox_synthesizer_create_metas_json
///     - ::voicevox_synthesizer_create_audio_query
///     - ::voicevox_synthesizer_create_audio_query_from_kana
///     - ::voicevox_synthesizer_create_accent_phrases
///     - ::voicevox_synthesizer_create_accent_phrases_from_kana
///     - ::voicevox_synthesizer_replace_mora_data
///     - ::voicevox_synthesizer_replace_phoneme_length
///     - ::voicevox_synthesizer_replace_mora_pitch
///     - ::voicevox_synthesizer_create_sing_frame_audio_query
///     - ::voicevox_synthesizer_create_sing_frame_f0
///     - ::voicevox_synthesizer_create_sing_frame_volume
///     - ::voicevox_user_dict_to_json
/// - 文字列の長さは生成時より変更されていてはならない。
/// - `string`がヌルポインタでないならば、<a href="#voicevox-core-safety">読み込みと書き込みについて有効</a>でなければならない。
/// - `string`がヌルポインタでないならば、以後<b>ダングリングポインタ</b>(_dangling pointer_)として扱われなくてはならない。
/// }
///
/// \no-orig-impl{voicevox_string_free}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_string_free(string: *mut c_char) {
    init_logger_once(LibMode::Pub);
    if let Some(string) = C_STRING_DROP_CHECKER.check(string) {
        // SAFETY: The safety contract must be upheld by the caller.
        drop(unsafe { CString::from_raw(string.as_ptr()) });
    }
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::voicevox_string_free の別名。非推奨。
///
/// @param [in] json 解放するJSON文字列。nullable
///
/// \safety{
/// - `json`がヌルポインタでないならば、以下のAPIで得られたポインタでなくてはいけない。
///     - ::voicevox_audio_query_create_from_accent_phrases
///     - ::voicevox_onnxruntime_create_supported_devices_json
///     - ::voicevox_voice_model_file_create_metas_json
///     - ::voicevox_open_jtalk_rc_analyze
///     - ::voicevox_synthesizer_create_metas_json
///     - ::voicevox_synthesizer_create_audio_query
///     - ::voicevox_synthesizer_create_audio_query_from_kana
///     - ::voicevox_synthesizer_create_accent_phrases
///     - ::voicevox_synthesizer_create_accent_phrases_from_kana
///     - ::voicevox_synthesizer_replace_mora_data
///     - ::voicevox_synthesizer_replace_phoneme_length
///     - ::voicevox_synthesizer_replace_mora_pitch
///     - ::voicevox_synthesizer_create_sing_frame_audio_query
///     - ::voicevox_synthesizer_create_sing_frame_f0
///     - ::voicevox_synthesizer_create_sing_frame_volume
///     - ::voicevox_user_dict_to_json
/// - 文字列の長さは生成時より変更されていてはならない。
/// - `json`がヌルポインタでないならば、<a href="#voicevox-core-safety">読み込みと書き込みについて有効</a>でなければならない。
/// - `json`がヌルポインタでないならば、以後<b>ダングリングポインタ</b>(_dangling pointer_)として扱われなくてはならない。
/// }
///
/// \no-orig-impl{voicevox_json_free}
#[unsafe(no_mangle)]
#[deprecated(note = "use 'voicevox_string_free' instead")]
pub unsafe extern "C" fn voicevox_json_free(json: *mut c_char) {
    // SAFETY: The safety contract must be upheld by the caller.
    unsafe { deprecated_fn_impl!("voicevox_json_free", voicevox_string_free(json)) }
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// バイト列を解放する。
///
/// ::voicevox_empty_bytes に対しては警告のログを出す。
///
/// @param [in] bytes 解放するバイト列。nullable
///
/// \safety{
/// - `bytes`がヌルポインタでないならば、以下のAPIで得られたポインタでなくてはいけない。
///     - ::voicevox_synthesizer_render
///     - ::voicevox_synthesizer_synthesis
///     - ::voicevox_synthesis_stream_next
///     - ::voicevox_synthesizer_tts
///     - ::voicevox_synthesizer_tts_from_kana
///     - ::voicevox_synthesizer_frame_synthesis
///     - ::voicevox_wav_from_s16le
/// - `bytes`がヌルポインタでも ::voicevox_empty_bytes でもないならば、<a href="#voicevox-core-safety">読み込みと書き込みについて有効</a>でなければならない。
/// - `bytes`がヌルポインタでも ::voicevox_empty_bytes でもないならば、以後<b>ダングリングポインタ</b>(_dangling pointer_)として扱われなくてはならない。
/// }
///
/// \no-orig-impl{voicevox_bytes_free}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_bytes_free(bytes: *mut u8) {
    init_logger_once(LibMode::Pub);
    U8_SLICE_OWNER.drop_for(bytes);
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::voicevox_bytes_free の別名。非推奨。
///
/// @param [in] wav 解放するWAVデータ。nullable
///
/// \safety{
/// - `wav`がヌルポインタでないならば、以下のAPIで得られたポインタでなくてはいけない。
///     - ::voicevox_synthesizer_render
///     - ::voicevox_synthesizer_synthesis
///     - ::voicevox_synthesis_stream_next
///     - ::voicevox_synthesizer_tts
///     - ::voicevox_synthesizer_tts_from_kana
///     - ::voicevox_synthesizer_frame_synthesis
///     - ::voicevox_wav_from_s16le
/// - `wav`がヌルポインタでも ::voicevox_empty_bytes でもないならば、<a href="#voicevox-core-safety">読み込みと書き込みについて有効</a>でなければならない。
/// - `wav`がヌルポインタでも ::voicevox_empty_bytes でもないならば、以後<b>ダングリングポインタ</b>(_dangling pointer_)として扱われなくてはならない。
/// }
///
/// \no-orig-impl{voicevox_wav_free}
#[unsafe(no_mangle)]
#[deprecated(note = "use 'voicevox_bytes_free' instead")]
pub extern "C" fn voicevox_wav_free(wav: *mut u8) {
    deprecated_fn_impl!("voicevox_wav_free", voicevox_bytes_free(wav))
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 結果コードに対応したメッセージ文字列を取得する。
///
/// @param [in] result_code 結果コード
///
/// @returns 結果コードに対応したメッセージ文字列
///
/// \examples{
/// ```c
/// const char *actual = voicevox_error_result_to_message(VOICEVOX_RESULT_OK);
/// const char *EXPECTED = "エラーが発生しませんでした";
/// assert(strcmp(actual, EXPECTED) == 0);
/// ```
///
/// ```c
/// const char *actual =
///     voicevox_error_result_to_message(VOICEVOX_RESULT_LOAD_MODEL_ERROR);
/// const char *EXPECTED = "modelデータ読み込みに失敗しました";
/// assert(strcmp(actual, EXPECTED) == 0);
/// ```
/// }
///
/// \no-orig-impl{voicevox_error_result_to_message}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_error_result_to_message(
    result_code: VoicevoxResultCode,
) -> *const c_char {
    init_logger_once(LibMode::Pub);
    let message = result_code::error_result_to_message(result_code);
    C_STRING_DROP_CHECKER.blacklist(message).as_ptr()
}

/// ユーザー辞書。
///
/// \orig-impl{VoicevoxUserDict}
#[derive(Debug, Educe)]
#[educe(Default(expression = Self { _padding: MaybeUninit::uninit() }))]
pub struct VoicevoxUserDict {
    _padding: MaybeUninit<[u8; 1]>,
}

/// ユーザー辞書の単語。
///
/// \orig-impl{VoicevoxUserDictWord}
#[derive(Clone, Copy)]
#[repr(C)]
pub struct VoicevoxUserDictWord {
    /// 表記
    surface: *const c_char,
    /// 読み
    pronunciation: *const c_char,
    /// アクセント型
    accent_type: usize,
    /// 単語の種類
    word_type: VoicevoxUserDictWordType,
    /// 優先度
    priority: u8,
}

/// ユーザー辞書の単語の種類。
///
/// \orig-impl{VoicevoxUserDictWordType}
#[repr(i32)]
#[allow(
    non_camel_case_types,
    reason = "実際に公開するC APIとの差異をできるだけ少なくするため"
)]
#[derive(Copy, Clone)]
pub enum VoicevoxUserDictWordType {
    /// 固有名詞。
    VOICEVOX_USER_DICT_WORD_TYPE_PROPER_NOUN = 0,
    /// 一般名詞。
    VOICEVOX_USER_DICT_WORD_TYPE_COMMON_NOUN = 1,
    /// 動詞。
    VOICEVOX_USER_DICT_WORD_TYPE_VERB = 2,
    /// 形容詞。
    VOICEVOX_USER_DICT_WORD_TYPE_ADJECTIVE = 3,
    /// 接尾辞。
    VOICEVOX_USER_DICT_WORD_TYPE_SUFFIX = 4,
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ::VoicevoxUserDictWord を最低限のパラメータで作成する。
///
/// @param [in] surface 表記
/// @param [in] pronunciation 読み
/// @param [in] accent_type アクセント型
/// @returns ::VoicevoxUserDictWord
///
/// \orig-impl{voicevox_user_dict_word_make}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_user_dict_word_make(
    surface: *const c_char,
    pronunciation: *const c_char,
    accent_type: usize,
) -> VoicevoxUserDictWord {
    init_logger_once(LibMode::Pub);
    VoicevoxUserDictWord {
        surface,
        pronunciation,
        accent_type,
        word_type: DEFAULT_WORD_TYPE.into(),
        priority: voicevox_core::UserDictWordPriority::default().get(),
    }
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書をb>構築</b>(_construct_)する。
///
/// @returns ::VoicevoxUserDict
///
/// \orig-impl{voicevox_user_dict_new}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_user_dict_new() -> NonNull<VoicevoxUserDict> {
    init_logger_once(LibMode::Pub);
    VoicevoxUserDict::new(Default::default())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書にファイルを読み込ませる。
///
/// @param [in] user_dict ユーザー辞書
/// @param [in] dict_path 読み込む辞書ファイルのパス
/// @returns 結果コード
///
/// \safety{
/// - `dict_path`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_load}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_user_dict_load(
    user_dict: *const VoicevoxUserDict,
    dict_path: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let dict_path = ensure_utf8(unsafe { CStr::from_ptr(dict_path) })?;
        user_dict.body().load(dict_path)?;

        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書に単語を追加する。
///
/// @param [in] ユーザー辞書
/// @param [in] word 追加する単語
/// @param [out] output_word_uuid 追加した単語のUUID
/// @returns 結果コード
///
/// # Safety
/// @param user_dict は有効な :VoicevoxUserDict のポインタであること
///
/// \safety{
/// - `word->surface`と`word->pronunciation`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `output_word_uuid`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_add_word}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_user_dict_add_word(
    user_dict: *const VoicevoxUserDict,
    word: *const VoicevoxUserDictWord,
    output_word_uuid: NonNull<[u8; 16]>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let word = unsafe { word.read_unaligned().try_into_word() }?;
        let uuid = user_dict.body().add_word(word)?;
        // SAFETY: The safety contract must be upheld by the caller.
        unsafe { output_word_uuid.write_unaligned(uuid.into_bytes()) };

        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書の単語を更新する。
///
/// @param [in] user_dict ユーザー辞書
/// @param [in] word_uuid 更新する単語のUUID
/// @param [in] word 新しい単語のデータ
/// @returns 結果コード
///
/// \safety{
/// - `word_uuid`は<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// - `word->surface`と`word->pronunciation`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_update_word}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_user_dict_update_word(
    user_dict: *const VoicevoxUserDict,
    word_uuid: &[u8; 16],
    word: *const VoicevoxUserDictWord,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let word_uuid = Uuid::from_slice(word_uuid).map_err(CApiError::InvalidUuid)?;
        // SAFETY: The safety contract must be upheld by the caller.
        let word = unsafe { word.read_unaligned().try_into_word() }?;
        user_dict.body().update_word(word_uuid, word)?;

        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書から単語を削除する。
///
/// @param [in] user_dict ユーザー辞書
/// @param [in] word_uuid 削除する単語のUUID
/// @returns 結果コード
///
/// \safety{
/// - `word_uuid`は<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_remove_word}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_user_dict_remove_word(
    user_dict: *const VoicevoxUserDict,
    word_uuid: &[u8; 16],
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        let word_uuid = Uuid::from_slice(word_uuid).map_err(CApiError::InvalidUuid)?;
        user_dict.body().remove_word(word_uuid)?;
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
// FIXME: infallibleなので、`char*`を戻り値にしてもよいはず
/// ユーザー辞書の単語をJSON形式で出力する。
///
/// 生成したJSON文字列を解放するには ::voicevox_string_free を使う。
///
/// @param [in] user_dict ユーザー辞書
/// @param [out] output_json 出力先
/// @returns 結果コード
///
/// \safety{
/// - `output_json`は<a href="#voicevox-core-safety">書き込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_to_json}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_user_dict_to_json(
    user_dict: *const VoicevoxUserDict,
    output_json: NonNull<*mut c_char>,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    let json = user_dict.body().to_json();
    let json = CString::new(json).expect("\\0を含まない文字列であることが保証されている");
    // SAFETY: The safety contract must be upheld by the caller.
    unsafe { output_json.write_unaligned(C_STRING_DROP_CHECKER.whitelist(json).into_raw()) };
    VoicevoxResultCode::VOICEVOX_RESULT_OK
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// 他のユーザー辞書をインポートする。
///
/// @param [in] user_dict ユーザー辞書
/// @param [in] other_dict インポートするユーザー辞書
/// @returns 結果コード
///
/// \orig-impl{voicevox_user_dict_import}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_user_dict_import(
    user_dict: *const VoicevoxUserDict,
    other_dict: *const VoicevoxUserDict,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        user_dict.body().import(&other_dict.body())?;
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書をファイルに保存する。
///
/// @param [in] user_dict ユーザー辞書
/// @param [in] path 保存先のファイルパス
///
/// \safety{
/// - `path`はヌル終端文字列を指し、かつ<a href="#voicevox-core-safety">読み込みについて有効</a>でなければならない。
/// }
///
/// \orig-impl{voicevox_user_dict_save}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voicevox_user_dict_save(
    user_dict: *const VoicevoxUserDict,
    path: *const c_char,
) -> VoicevoxResultCode {
    init_logger_once(LibMode::Pub);
    into_result_code_with_error((|| {
        // SAFETY: The safety contract must be upheld by the caller.
        let path = ensure_utf8(unsafe { CStr::from_ptr(path) })?;
        user_dict.body().save(path)?;
        Ok(())
    })())
}

// SAFETY: voicevox_core_c_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
/// ユーザー辞書を<b>破棄</b>(_destruct_)する。
///
/// 破棄対象への他スレッドでのアクセスが存在する場合、それらがすべて終わるのを待ってから破棄する。
///
/// この関数の呼び出し後に破棄し終えた対象にアクセスすると、プロセスを異常終了する。
///
/// @param [in] user_dict 破棄対象。nullable
///
/// \no-orig-impl{voicevox_user_dict_delete}
#[unsafe(no_mangle)]
pub extern "C" fn voicevox_user_dict_delete(user_dict: *mut VoicevoxUserDict) {
    init_logger_once(LibMode::Pub);
    user_dict.drop_body();
}
