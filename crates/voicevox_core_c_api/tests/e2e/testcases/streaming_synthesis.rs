use std::{
    env,
    ffi::{CStr, CString},
    io::Cursor,
    ptr, slice,
};

use assert_cmd::assert::AssertResult;
use libloading::Library;
use serde::{Deserialize, Serialize};
use test_util::{
    ONNXRUNTIME_DYLIB_PATH, OPEN_JTALK_DIC_DIR,
    c_api::{
        self, CApi, VOICEVOX_FRAME_RATE, VoicevoxInitializeOptions, VoicevoxLoadOnnxruntimeOptions,
        VoicevoxResultCode_VOICEVOX_RESULT_OK as OK,
        VoicevoxResultCode_VOICEVOX_RESULT_SEGMENT_LENGTH_TOO_SHORT_ERROR as SEGMENT_LENGTH_TOO_SHORT,
        VoicevoxResultCode_VOICEVOX_RESULT_START_OFFSET_OUT_OF_BOUNDS_ERROR as START_OFFSET_OUT_OF_BOUNDS,
        VoicevoxStreamingSynthesisOptions,
    },
};

use crate::assert_cdylib::{self, Utf8Output, case};

case!(TestCase);

#[derive(Serialize, Deserialize)]
struct TestCase;

// 9 + 19 + 9 = 37フレーム。疑問文の調整を有効にすると14フレーム増える。
fn query(rate: u32) -> CString {
    let json = serde_json::json!({
        "accent_phrases": [{
            "moras": [{"text": "ア", "vowel": "a", "vowel_length": 0.2, "pitch": 5.0}],
            "accent": 1,
            "is_interrogative": true,
        }],
        "speedScale": 1.0,
        "pitchScale": 0.0,
        "intonationScale": 1.0,
        "volumeScale": 1.0,
        "prePhonemeLength": 0.1,
        "postPhonemeLength": 0.1,
        "outputSamplingRate": rate,
        "outputStereo": true,
    });
    CString::new(json.to_string()).unwrap()
}

#[typetag::serde(name = "streaming_synthesis")]
impl assert_cdylib::TestCase for TestCase {
    unsafe fn exec(&self, lib: Library) -> anyhow::Result<()> {
        const STYLE_ID: u32 = 302;

        // Avoid logging the expected errors below.
        // SAFETY: This case runs in its own subprocess, which is still single-threaded.
        unsafe { env::set_var("RUST_LOG", "off") };
        // SAFETY: The safety contract must be upheld by the caller.
        let lib = unsafe { CApi::from_library(lib) }?;

        let ort_path = CString::new(ONNXRUNTIME_DYLIB_PATH)?;
        let dic_dir = CString::new(OPEN_JTALK_DIC_DIR)?;
        let mut ort = ptr::null();
        let mut open_jtalk = ptr::null_mut();
        let mut synthesizer = ptr::null_mut();
        let mut model = ptr::null_mut();
        let mut model_id = [0; 16];
        // SAFETY: The paths are valid C strings and all output pointers are writable.
        // Each handle is used only after its constructor succeeds.
        unsafe {
            assert_eq!(
                OK,
                lib.voicevox_onnxruntime_load_once(
                    VoicevoxLoadOnnxruntimeOptions {
                        filename: ort_path.as_ptr(),
                    },
                    &mut ort,
                )
            );
            assert_eq!(
                OK,
                lib.voicevox_open_jtalk_rc_new(dic_dir.as_ptr(), &mut open_jtalk)
            );
            assert_eq!(
                OK,
                lib.voicevox_synthesizer_new(
                    ort,
                    open_jtalk,
                    VoicevoxInitializeOptions {
                        acceleration_mode:
                            c_api::VoicevoxAccelerationMode_VOICEVOX_ACCELERATION_MODE_CPU,
                        cpu_num_threads: 1,
                    },
                    &mut synthesizer,
                )
            );
            lib.voicevox_open_jtalk_rc_delete(open_jtalk);
            assert_eq!(
                OK,
                lib.voicevox_voice_model_file_open(
                    c_api::SAMPLE_VOICE_MODEL_FILE_PATH.as_ptr(),
                    &mut model,
                )
            );
            assert_eq!(
                OK,
                lib.voicevox_synthesizer_load_voice_model(
                    synthesizer,
                    model,
                    lib.voicevox_make_default_load_voice_model_options(),
                )
            );
            lib.voicevox_voice_model_file_id(model, &mut model_id);
            lib.voicevox_voice_model_file_delete(model);
        }

        let create = |query: &CStr, style_id, options| {
            let mut stream = ptr::null_mut();
            // SAFETY: `query` is a valid C string and `stream` is writable.
            let code = unsafe {
                lib.voicevox_synthesizer_streaming_synthesis(
                    synthesizer,
                    query.as_ptr(),
                    style_id,
                    options,
                    &mut stream,
                )
            };
            if code == OK {
                assert!(!stream.is_null());
                Ok(stream)
            } else {
                assert!(stream.is_null());
                Err(code)
            }
        };

        // SAFETY: The default constructor has no safety requirements.
        let defaults = unsafe { lib.voicevox_make_default_streaming_synthesis_options() };
        assert_eq!(0.0, defaults.start_offset);
        assert_eq!(0.3, defaults.segment_length);
        assert!(defaults.enable_interrogative_upspeak);

        let audio_query = query(24000);
        assert_eq!(
            Err(c_api::VoicevoxResultCode_VOICEVOX_RESULT_INVALID_AUDIO_QUERY_ERROR),
            create(c"{}", STYLE_ID, defaults),
        );
        assert_eq!(
            Err(c_api::VoicevoxResultCode_VOICEVOX_RESULT_STYLE_NOT_FOUND_ERROR),
            create(&audio_query, 0, defaults),
        );
        for (start_offset, segment_length, expected) in [
            (-1.0, 0.3, START_OFFSET_OUT_OF_BOUNDS),
            (f64::NAN, 0.3, START_OFFSET_OUT_OF_BOUNDS),
            (38.0 / VOICEVOX_FRAME_RATE, 0.3, START_OFFSET_OUT_OF_BOUNDS),
            (0.0, 0.0, SEGMENT_LENGTH_TOO_SHORT),
            (0.0, 0.5 / VOICEVOX_FRAME_RATE, SEGMENT_LENGTH_TOO_SHORT),
            (0.0, f64::NAN, SEGMENT_LENGTH_TOO_SHORT),
        ] {
            let options = VoicevoxStreamingSynthesisOptions {
                start_offset,
                segment_length,
                enable_interrogative_upspeak: false,
            };
            assert_eq!(Err(expected), create(&audio_query, STYLE_ID, options));
        }

        // 途中で破棄しても、既に取得したヘッダーは有効。
        let partial = create(&audio_query, STYLE_ID, defaults).unwrap();
        let mut length = 0;
        let mut header = ptr::null_mut();
        // SAFETY: Both outputs are writable. The returned buffer is owned independently.
        unsafe {
            assert_eq!(
                OK,
                lib.voicevox_synthesis_stream_next(partial, &mut length, &mut header)
            );
            lib.voicevox_synthesis_stream_delete(partial);
            assert_eq!(44, length);
            assert_eq!(b"RIFF", slice::from_raw_parts(header, 4));
            lib.voicevox_bytes_free(header);
        }

        let stream = create(&audio_query, STYLE_ID, defaults).unwrap();
        let resampled = create(
            &query(44100),
            STYLE_ID,
            VoicevoxStreamingSynthesisOptions {
                start_offset: 1.0 / VOICEVOX_FRAME_RATE,
                segment_length: 8.0 / VOICEVOX_FRAME_RATE,
                enable_interrogative_upspeak: false,
            },
        )
        .unwrap();
        // 1 Hzでは37フレーム分のPCMが0サンプルに丸められる。
        let empty_pcm = create(
            &query(1),
            STYLE_ID,
            VoicevoxStreamingSynthesisOptions {
                segment_length: 1.0,
                enable_interrogative_upspeak: false,
                ..defaults
            },
        )
        .unwrap();
        drop(audio_query);

        // SAFETY: `model_id` is valid for reads and `synthesizer` is no longer needed.
        unsafe {
            assert_eq!(
                OK,
                lib.voicevox_synthesizer_unload_voice_model(synthesizer, &model_id)
            );
            lib.voicevox_synthesizer_delete(synthesizer);
        }

        let next = |stream| {
            let mut len = usize::MAX;
            let mut chunk = ptr::dangling_mut();
            // SAFETY: Both outputs are writable and the stream is still alive.
            assert_eq!(OK, unsafe {
                lib.voicevox_synthesis_stream_next(stream, &mut len, &mut chunk)
            });
            if chunk.is_null() {
                assert_eq!(0, len);
                return None;
            }
            if len == 0 {
                // SAFETY: `voicevox_empty_bytes` is immutable.
                assert_eq!(unsafe { *lib.voicevox_empty_bytes() }, chunk);
                return Some(Vec::new());
            }
            // SAFETY: `chunk` is valid for `len` bytes until freed.
            let bytes = unsafe { slice::from_raw_parts(chunk, len) }.to_vec();
            unsafe { lib.voicevox_bytes_free(chunk) };
            Some(bytes)
        };
        let header = next(stream).unwrap();
        assert_eq!(44, header.len());
        let params = waveadapter::header::read_wav_header(Cursor::new(header))?;
        assert_eq!(51 * 256 * 4, params.data_length);
        assert_eq!(28 * 256 * 4, next(stream).unwrap().len());
        assert_eq!(23 * 256 * 4, next(stream).unwrap().len());
        assert_eq!(None, next(stream));
        assert_eq!(None, next(stream));

        let header = next(resampled).unwrap();
        let params = waveadapter::header::read_wav_header(Cursor::new(header))?;
        assert_eq!(44100, params.fmt.sample_rate);
        assert_eq!(2, params.fmt.channels);
        let samples = (36.0 * 44100.0 / VOICEVOX_FRAME_RATE).round() as u64;
        assert_eq!(samples * 4, params.data_length);
        let mut pcm_len = 0;
        for _ in 0..5 {
            pcm_len += next(resampled).unwrap().len() as u64;
        }
        assert_eq!(None, next(resampled));
        assert_eq!(params.data_length, pcm_len);

        assert_eq!(44, next(empty_pcm).unwrap().len());
        assert_eq!(Some(vec![]), next(empty_pcm));
        assert_eq!(None, next(empty_pcm));

        // SAFETY: These streams have not yet been deleted.
        unsafe {
            lib.voicevox_synthesis_stream_delete(stream);
            lib.voicevox_synthesis_stream_delete(resampled);
            lib.voicevox_synthesis_stream_delete(empty_pcm);
        }
        Ok(())
    }

    fn assert_output(&self, output: Utf8Output) -> AssertResult {
        output
            .assert()
            .try_success()?
            .try_stdout("")?
            .try_stderr("")
    }
}
