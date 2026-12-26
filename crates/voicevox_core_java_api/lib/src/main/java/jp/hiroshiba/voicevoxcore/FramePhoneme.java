package jp.hiroshiba.voicevoxcore;

import com.google.gson.annotations.Expose;
import com.google.gson.annotations.SerializedName;
import jakarta.annotation.Nonnull;
import jakarta.annotation.Nullable;
import jp.hiroshiba.voicevoxcore.exceptions.InvalidQueryException;
import jp.hiroshiba.voicevoxcore.internal.Dll;

/**
 * 音素の情報。
 *
 * <p>このクラスは不正な状態を表現しうる。どのような状態が不正なのかについては{@link #validate}を参照。このクラスを使う関数は、不正な状態に対して{@link
 * InvalidQueryException}をスローする。
 *
 * <p>コンストラクト時には、不正な状態であるかの検証は行われない。外部からのデータが不正でないことを確かめるには、コンストラクト後に{@code validate()}を用いる必要がある。
 *
 * <pre>{@code
 * FramePhoneme framePhoneme = (new Gson()).fromJson(json, FramePhoneme.class);
 * framePhoneme.validate();
 * }</pre>
 *
 * <p>Gsonにおいてはフィールド名はsnake_caseとなる。<a
 * href="https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/serialization.md"
 * target="_blank">データのシリアライゼーション</a>を参照。
 *
 * <p>Gsonについては将来的には <a href="https://github.com/VOICEVOX/voicevox_core/issues/984"
 * target="_blank">Jacksonに切り替わる予定</a> 。
 */
public final class FramePhoneme implements Cloneable {
  static {
    Dll.loadLibrary();
  }

  /** 音素。 */
  @Expose
  @Nonnull
  @SuppressWarnings("NullableProblems")
  public String phoneme;

  /** 音素のフレーム長。 */
  @SerializedName("frame_length")
  @Expose
  public long frameLength;

  /** 音符のID。 */
  @SerializedName("note_id")
  @Expose
  @Nullable
  public String noteId;

  /**
   * 音高・音量の生成に使う乱数のシード設定。
   *
   * <p>{@code null}の場合は毎回ランダムなシードが使われる。
   *
   * <p>古い形式の音声モデルに含まれるスタイルに対しては無視される。無視されるかどうかは、将来的には{@link StyleMeta}からわかるようになる予定。仕様は<a
   * href="https://github.com/VOICEVOX/voicevox_project/issues/102">VOICEVOX/voicevox_project#102</a>にて策定中。<a
   * href="https://github.com/VOICEVOX/voicevox_vvm">VOICEVOX/voicevox_vvm</a>にてリリースされている最新の音声モデルファイルはすべて対応済み。
   *
   * <p>対応するモデルで{@link FrameAudioQuery}を生成するときに、ランダムな{@link Seeding#seed シード値}で設定される。
   */
  @Expose @Nullable public Seeding seeding;

  private FramePhoneme() {
    phoneme = "";
    frameLength = 0;
  }

  public FramePhoneme(@Nonnull String phoneme, long frameLength, @Nullable String noteId) {
    this(phoneme, frameLength, noteId, null);
  }

  public FramePhoneme(
      @Nonnull String phoneme,
      long frameLength,
      @Nullable String noteId,
      @Nullable Seeding seeding) {
    this.phoneme = phoneme;
    this.frameLength = frameLength;
    this.noteId = noteId;
    this.seeding = seeding;
  }

  /**
   * このインスタンスが不正であるときエラーを返す。
   *
   * <p>不正であるとは、{@code @throws}で示す条件を満たすことである。
   *
   * @throws InvalidQueryException 次のうちどれかを満たす場合
   *     <ul>
   *       <li><a
   *           href="https://voicevox.github.io/voicevox_core/apis/rust_api/voicevox_core/struct.FramePhoneme.html">Rust
   *           APIの{@code FramePhoneme}型</a>としてデシリアライズ不可。
   *           <ul>
   *             <li>{@link #phoneme}が音素として不正。
   *             <li>{@link #frameLength}が負であるか、もしくは2<sup>53</sup>-1を超過する。
   *           </ul>
   *     </ul>
   */
  public void validate() {
    rsValidate();
  }

  @Override
  public boolean equals(Object obj) {
    if (!(obj instanceof FramePhoneme)) return false;
    FramePhoneme other = (FramePhoneme) obj;

    return phoneme.equals(other.phoneme)
        && frameLength == other.frameLength
        && (noteId == null ? other.noteId == null : noteId.equals(other.noteId))
        && (seeding == null ? other.seeding == null : seeding.equals(other.seeding));
  }

  @Override
  public FramePhoneme clone() {
    FramePhoneme ret = new FramePhoneme();
    ret.phoneme = phoneme;
    ret.frameLength = frameLength;
    ret.noteId = noteId;
    ret.seeding = seeding == null ? null : seeding.clone();
    return ret;
  }

  private native void rsValidate();
}
