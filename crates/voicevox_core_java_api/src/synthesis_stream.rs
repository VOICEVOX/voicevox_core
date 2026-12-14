use std::sync::{Arc, Mutex};

use jni::{
    JNIEnv,
    objects::JObject,
    sys::{JNI_FALSE, jboolean, jbyteArray},
};
use voicevox_core::__internal::interop::PeekIfEmpty as _;

use crate::common::{Closable, HasJavaClassIdent, throw_if_err};

pub(crate) type SynthesisStream = Arc<Closable<SynthesisStreamBody>>;

/// [`Closable`]に入れるための、[`voicevox_core::blocking::SynthesisStream`]のラッパー。
///
/// [`Closable::read`]は共有参照しか返さないので、`next`のための可変参照は[`Mutex`]で得る。
pub(crate) struct SynthesisStreamBody(Mutex<voicevox_core::blocking::SynthesisStream<'static>>);

impl SynthesisStreamBody {
    pub(crate) fn new(stream: voicevox_core::blocking::SynthesisStream<'_>) -> Self {
        Self(Mutex::new(stream.into_static()))
    }
}

impl HasJavaClassIdent for SynthesisStreamBody {
    const JAVA_CLASS_IDENT: &str = "SynthesisStream";
}

// SAFETY: voicevox_core_java_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_jp_hiroshiba_voicevoxcore_blocking_SynthesisStream_rsHasNext<
    'local,
>(
    env: JNIEnv<'local>,
    this: JObject<'local>,
) -> jboolean {
    throw_if_err(env, JNI_FALSE, |env| {
        // SAFETY:
        // - The safety contract must be upheld by the caller.
        // - `jp.hiroshiba.voicevoxcore.blocking.SynthesisStream.handle` must correspond to
        //   `self::SynthesisStream`.
        let internal =
            unsafe { env.get_rust_field::<_, _, SynthesisStream>(&this, "handle") }?.clone();
        let internal = internal.read()?;

        let is_empty = internal
            .0
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .is_empty();

        Ok((!is_empty).into())
    })
}

// SAFETY: voicevox_core_java_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_jp_hiroshiba_voicevoxcore_blocking_SynthesisStream_rsNext<'local>(
    env: JNIEnv<'local>,
    this: JObject<'local>,
) -> jbyteArray {
    throw_if_err(env, std::ptr::null_mut(), |env| {
        // SAFETY:
        // - The safety contract must be upheld by the caller.
        // - `jp.hiroshiba.voicevoxcore.blocking.SynthesisStream.handle` must correspond to
        //   `self::SynthesisStream`.
        let internal =
            unsafe { env.get_rust_field::<_, _, SynthesisStream>(&this, "handle") }?.clone();
        let internal = internal.read()?;

        let pcm = internal.0.lock().unwrap_or_else(|e| panic!("{e}")).next();

        match pcm {
            Some(pcm) => Ok(env.byte_array_from_slice(&pcm?)?.into_raw()),
            None => Ok(std::ptr::null_mut()),
        }
    })
}

// SAFETY: voicevox_core_java_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_jp_hiroshiba_voicevoxcore_blocking_SynthesisStream_rsClose<
    'local,
>(
    env: JNIEnv<'local>,
    this: JObject<'local>,
) {
    throw_if_err(env, (), |env| {
        // `VoiceModelFile`と違い`take_rust_field`ではなく`get_rust_field`を使う。
        // `Closeable#close`は複数回呼べる必要があり、また`close`の後の`next`は
        // `IllegalStateException`にしたいため、`handle`は`rsDrop`まで残しておく。
        //
        // SAFETY:
        // - The safety contract must be upheld by the caller.
        // - `jp.hiroshiba.voicevoxcore.blocking.SynthesisStream.handle` must correspond to
        //   `self::SynthesisStream`.
        let internal =
            unsafe { env.get_rust_field::<_, _, SynthesisStream>(&this, "handle") }?.clone();
        internal.close();
        Ok(())
    })
}

// SAFETY: voicevox_core_java_apiを構成するライブラリの中に、これと同名のシンボルは存在しない
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_jp_hiroshiba_voicevoxcore_blocking_SynthesisStream_rsDrop<'local>(
    env: JNIEnv<'local>,
    this: JObject<'local>,
) {
    throw_if_err(env, (), |env| {
        // SAFETY:
        // - The safety contract must be upheld by the caller.
        // - `jp.hiroshiba.voicevoxcore.blocking.SynthesisStream.handle` must correspond to
        //   `self::SynthesisStream`.
        unsafe { env.take_rust_field::<_, _, SynthesisStream>(&this, "handle") }?;
        Ok(())
    })
}
