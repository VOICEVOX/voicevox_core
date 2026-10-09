use std::env;

use rstest::rstest;
use voicevox_core::{
    AccelerationMode, StyleId,
    blocking::{Onnxruntime, Synthesizer, VoiceModelFile},
};

const ENV_ONNXRUNTIME: &str = "VVCORE_TEST_MIGRAPHX_ONNXRUNTIME";
const ENV_VVM: &str = "VVCORE_TEST_MIGRAPHX_VVM";

#[rstest]
#[case::talk(StyleId(1))]
#[case::streaming_talk(StyleId(302))]
fn synthesis_on_migraphx_has_same_length_as_cpu(#[case] style_id: StyleId) -> anyhow::Result<()> {
    // Not `#[ignore]`, because CI runs tests with `--include-ignored`.
    // Not a check of `supported_devices`, because it would hide a broken detection.
    let Some(onnxruntime) = env::var_os(ENV_ONNXRUNTIME) else {
        eprintln!("skipped: `{ENV_ONNXRUNTIME}` is not set");
        return Ok(());
    };
    let vvm =
        env::var_os(ENV_VVM).unwrap_or_else(|| test_util::SAMPLE_VOICE_MODEL_FILE_PATH.into());

    let ort = Onnxruntime::load_once().filename(onnxruntime).perform()?;
    let devices = ort.supported_devices()?;
    assert!(devices.migraphx);
    // CUDA and DirectML are tried before MIGraphX.
    assert!(!devices.cuda && !devices.dml);

    let model = VoiceModelFile::open(vvm)?;
    let synthesize = |mode| -> anyhow::Result<_> {
        let synth = Synthesizer::builder(ort).acceleration_mode(mode).build()?;
        synth.load_voice_model(&model).perform()?;
        let query = synth.create_audio_query_from_kana("コ'レワ/テ_スト'デ_ス", style_id)?;
        let wav = synth.synthesis(&query, style_id).perform()?;
        Ok((synth.is_gpu_mode(), wav))
    };

    let (is_gpu_mode, cpu_wav) = synthesize(AccelerationMode::Cpu)?;
    assert!(!is_gpu_mode);
    let (is_gpu_mode, migraphx_wav) = synthesize(AccelerationMode::Gpu)?;
    assert!(is_gpu_mode);

    // Not an exact match, because GPU results can differ a little.
    assert_eq!(cpu_wav.len(), migraphx_wav.len());
    Ok(())
}
