package jp.hiroshiba.voicevoxcore;

import com.google.gson.JsonDeserializationContext;
import com.google.gson.JsonDeserializer;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.annotations.Expose;
import com.google.gson.annotations.JsonAdapter;
import java.lang.reflect.Type;

/**
 * 音素ごとの乱数のシード設定。
 *
 * @see FramePhoneme#seeding
 */
@JsonAdapter(Seeding.Deserializer.class)
public final class Seeding implements Cloneable {
  /**
   * 乱数シード値。
   *
   * <p>同じ{@link Score 楽譜}内で重複すると、{@link #offset}にかかわらず音高・音量の再生成時に{@code WARN}レベルのログが出る。
   */
  @Expose public int seed;

  /**
   * 乱数列のオフセット。
   *
   * <p>シード値から生成される乱数列を先頭から何フレーム分ずらして使うかを表す。
   *
   * <p>{@link FrameAudioQuery}の生成時には{@code 0}が設定される。
   */
  @Expose public int offset;

  public Seeding(int seed, int offset) {
    this.seed = seed;
    this.offset = offset;
  }

  // Gsonの標準のデシリアライズでは、省略されたintフィールドが0になってしまう。
  static final class Deserializer implements JsonDeserializer<Seeding> {
    @Override
    public Seeding deserialize(JsonElement json, Type typeOfT, JsonDeserializationContext context) {
      JsonObject fields = context.deserialize(json, JsonObject.class);
      return new Seeding(requiredInt(fields, "seed"), requiredInt(fields, "offset"));
    }

    private static int requiredInt(JsonObject fields, String name) {
      JsonElement value = fields.get(name);
      if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) {
        throw new JsonParseException("Expected an integer for " + name);
      }
      try {
        return Integer.parseInt(value.getAsString());
      } catch (NumberFormatException e) {
        throw new JsonParseException("Expected a signed 32-bit integer for " + name, e);
      }
    }
  }

  @Override
  public boolean equals(Object obj) {
    if (!(obj instanceof Seeding)) return false;
    Seeding other = (Seeding) obj;
    return seed == other.seed && offset == other.offset;
  }

  @Override
  public int hashCode() {
    return 31 * seed + offset;
  }

  @Override
  public Seeding clone() {
    return new Seeding(seed, offset);
  }
}
