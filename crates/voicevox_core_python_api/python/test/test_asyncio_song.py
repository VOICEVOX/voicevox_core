"""
歌唱音声合成を行う。

``test_blocking_song`` と対になる。
"""

import multiprocessing
import platform
import struct
import wave
from io import BytesIO

import conftest
import pytest
import pytest_asyncio
from voicevox_core import FRAME_RATE, Note, NoteId, Score, StyleId
from voicevox_core.asyncio import Onnxruntime, OpenJtalk, Synthesizer, VoiceModelFile


@pytest.mark.asyncio
async def test(synthesizer: Synthesizer) -> None:
    SINGING_TEACHER = StyleId(6000)
    SINGER = StyleId(3000)

    SCORE = Score(
        [
            Note(15, "", id=NoteId("①")),
            Note(45, "ド", key=60, id=NoteId("②")),
            Note(45, "レ", key=62, id=NoteId("③")),
            Note(45, "ミ", key=64, id=NoteId("④")),
            Note(15, "", id=NoteId("⑤")),
        ],
    )

    NUM_TOTAL_FRAMES = sum(note.frame_length for note in SCORE.notes)

    frame_audio_query = await synthesizer.create_sing_frame_audio_query(
        SCORE, SINGING_TEACHER
    )
    assert frame_audio_query.output_sampling_rate == 24000
    assert not frame_audio_query.output_stereo
    assert frame_audio_query.breathiness == [0.0] * NUM_TOTAL_FRAMES

    phonemes = [phoneme.phoneme for phoneme in frame_audio_query.phonemes]
    assert phonemes == ["pau", "d", "o", "r", "e", "m", "i", "pau"]

    note_ids = [phoneme.note_id for phoneme in frame_audio_query.phonemes]
    assert note_ids == ["①", "②", "②", "③", "③", "④", "④", "⑤"]

    assert all(
        n == NUM_TOTAL_FRAMES
        for n in [
            sum(phoneme.frame_length for phoneme in frame_audio_query.phonemes),
            len(frame_audio_query.f0),
            len(frame_audio_query.volume),
        ]
    )

    f0s = await synthesizer.create_sing_frame_f0(
        SCORE, frame_audio_query, SINGING_TEACHER
    )
    assert len(f0s) == NUM_TOTAL_FRAMES

    volumes = await synthesizer.create_sing_frame_volume(
        SCORE, frame_audio_query, SINGING_TEACHER
    )
    assert len(volumes) == NUM_TOTAL_FRAMES

    wav = await synthesizer.frame_synthesis(frame_audio_query, SINGER)

    with BytesIO(wav) as wav_buf, wave.open(wav_buf, "rb") as wav_read:
        # TODO: Python 3.15だと`Wave_read.getformat`というメソッドが入るらしい。
        assert wav_read.getnchannels() == 1
        assert wav_read.getsampwidth() == struct.calcsize("h")
        assert wav_read.getframerate() == 24000
        assert wav_read.getnframes() == NUM_TOTAL_FRAMES * int(24000.0 / FRAME_RATE)
        assert wav_read.getcomptype() == "NONE"
        assert (
            len(wav_read.readframes(wav_read.getnframes()))
            == wav_read.getnframes() * wav_read.getsampwidth()
        )


@pytest_asyncio.fixture
async def synthesizer() -> Synthesizer:
    onnxruntime = await Onnxruntime.load_once(filename=conftest.onnxruntime_filename)
    open_jtalk = await OpenJtalk.new(conftest.open_jtalk_dic_dir)
    synthesizer = Synthesizer(
        onnxruntime,
        open_jtalk,
        acceleration_mode="CPU",
        cpu_num_threads=max(
            multiprocessing.cpu_count(), 2
        )  # https://github.com/VOICEVOX/voicevox_core/issues/888
        if platform.system() == "Darwin"
        else 0,  # default
    )
    async with await VoiceModelFile.open(conftest.model_dir) as model:
        await synthesizer.load_voice_model(model)
    return synthesizer
