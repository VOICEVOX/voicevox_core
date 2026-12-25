import logging

import pytest
import voicevox_core
from voicevox_core import FrameAudioQuery, FramePhoneme, Note, Score, Seeding


@pytest.mark.parametrize("kwargs", [{"seed": 0}, {"offset": 0}])
def test_seeding_requires_both_seed_and_offset(kwargs: dict[str, int]) -> None:
    with pytest.raises(TypeError):
        Seeding(**kwargs)


def test_frame_query_defaults_and_validation() -> None:
    phoneme = FramePhoneme("pau", 2)
    query = frame_audio_query([phoneme])
    assert phoneme.seeding is None
    assert query.tension == [0.0, 0.0]
    phoneme.seeding = Seeding(seed=-(2**31), offset=-1)
    query.tension = [-0.5, 0.5]
    query.validate()

    phoneme.seeding.offset = 2**31
    with pytest.raises(voicevox_core.InvalidQueryError):
        phoneme.validate()
    phoneme.seeding.offset = 2**31 - 1
    query.tension = [float("nan"), 0.0]
    with pytest.raises(voicevox_core.InvalidQueryError):
        query.validate()


@pytest.mark.parametrize("length", [0, 1, 2, 3])
def test_tension_length_warning(length: int, caplog: pytest.LogCaptureFixture) -> None:
    query = frame_audio_query([FramePhoneme("pau", 2)])
    query.tension = [0.5] * length
    query.validate()
    voicevox_core.ensure_compatible(Score([Note(2, "")]), query)

    warnings = [
        r.getMessage()
        for r in caplog.records
        if r.levelno == logging.WARNING and "tension" in r.getMessage()
    ]
    assert len(warnings) == (0 if length == 2 else 2)
    for warning in warnings:
        assert f"expected 2, got {length}" in warning
        assert "next breaking release" in warning


def test_compatible() -> None:
    voicevox_core.ensure_compatible(
        Score(
            [
                note(""),
                note("ド", key=0),
                note("レ", key=0),
                note("ミ", key=0),
                note(""),
            ],
        ),
        frame_audio_query(
            [
                frame_phoneme("pau"),
                frame_phoneme("d"),
                frame_phoneme("o"),
                frame_phoneme("r"),
                frame_phoneme("e"),
                frame_phoneme("m"),
                frame_phoneme("i"),
                frame_phoneme("pau"),
            ],
        ),
    )


def test_incompatible() -> None:
    with pytest.raises(voicevox_core.IncompatibleQueriesError):
        voicevox_core.ensure_compatible(
            Score([note(""), note("ア", key=0)]),
            frame_audio_query([frame_phoneme("pau"), frame_phoneme("i")]),
        )


def note(lyric: str, *, key: int | None = None) -> Note:
    return Note(0, lyric, key=key)


def frame_phoneme(phoneme: str) -> FramePhoneme:
    return FramePhoneme(phoneme, 0)


def frame_audio_query(phonemes: list[FramePhoneme]) -> FrameAudioQuery:
    return FrameAudioQuery([], [], phonemes, 1.0, 24000, False)
