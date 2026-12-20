use std::{
    ffi::{CStr, CString, c_char},
    mem::{DropGuard, MaybeUninit},
};

use serde::de::DeserializeOwned;
use test_util::c_api::{self, CApi, VoicevoxLoadOnnxruntimeOptions, VoicevoxOnnxruntime};

mod audio_feature_slicing;
mod audio_query_frame_length;
mod compatible_engine;
mod compatible_engine_load_model_before_initialize;
mod deprecated_fn_warnings;
mod double_delete_openjtalk;
mod double_delete_synthesizer;
mod double_delete_user_dict;
mod double_delete_voice_model_file;
mod ensure_compatible;
mod free_for_null;
mod global_info;
mod render_empty;
mod simple_tts;
mod song;
mod streaming_synthesis;
mod streaming_talk;
mod synthesizer_new_output_json;
mod tts;
mod user_dict_load;
mod user_dict_manipulate;

// Cargo 1.100以降はテスト用のDLLと実行ファイルの配置先が異なる。
// WindowsでSystem32のonnxruntime.dllを拾わないよう、テスト用のライブラリを絶対パスで指定する。
#[track_caller]
fn load_onnxruntime(lib: &CApi) -> *const VoicevoxOnnxruntime {
    let filename = CString::new(test_util::ONNXRUNTIME_DYLIB_PATH).unwrap();
    let mut onnxruntime = MaybeUninit::uninit();
    // SAFETY: `filename` is a valid C string and `onnxruntime` is valid for writes.
    let result = unsafe {
        lib.voicevox_onnxruntime_load_once(
            VoicevoxLoadOnnxruntimeOptions {
                filename: filename.as_ptr(),
            },
            onnxruntime.as_mut_ptr(),
        )
    };
    assert_eq!(c_api::VoicevoxResultCode_VOICEVOX_RESULT_OK, result);
    // SAFETY: `voicevox_onnxruntime_load_once` initializes `onnxruntime` on success.
    unsafe { onnxruntime.assume_init() }
}

/// C APIが返したJSON文字列をデシリアライズし、成否にかかわらず解放する。
///
/// # Safety
///
/// `json`は`lib.voicevox_string_free`で解放可能な有効なヌル終端文字列でなければならない。
/// 呼び出し後は`json`を使用してはならない。
unsafe fn parse_owned_json<T: DeserializeOwned>(
    lib: &CApi,
    json: *mut c_char,
) -> anyhow::Result<T> {
    let json = DropGuard::new(json, |json| {
        // SAFETY: The caller transfers ownership, and `T` cannot borrow from the string.
        unsafe { lib.voicevox_string_free(json) }
    });
    // SAFETY: The caller guarantees a valid string, kept alive by the guard.
    let json = unsafe { CStr::from_ptr(*json) };
    Ok(serde_json::from_str(json.to_str()?)?)
}
