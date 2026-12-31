package jp.hiroshiba.voicevoxcore;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertThrowsExactly;

import com.google.gson.Gson;
import com.google.gson.JsonParseException;
import java.util.Arrays;
import jp.hiroshiba.voicevoxcore.exceptions.IncompatibleQueriesException;
import jp.hiroshiba.voicevoxcore.exceptions.InvalidQueryException;
import org.junit.jupiter.api.Test;

class QueriesTest extends TestUtils {
  @Test
  void seedingJson() {
    Gson gson = new Gson();
    String fields = "{\"phoneme\":\"pau\",\"frame_length\":2";
    assertNull(gson.fromJson(fields + "}", FramePhoneme.class).seeding);
    assertNull(gson.fromJson(fields + ",\"seeding\":null}", FramePhoneme.class).seeding);

    FramePhoneme phoneme = new FramePhoneme("pau", 2, null, new Seeding(Integer.MIN_VALUE, -1));
    assertEquals(phoneme, gson.fromJson(gson.toJson(phoneme), FramePhoneme.class));
    for (String seeding :
        Arrays.asList(
            "{\"seed\":0}",
            "{\"offset\":0}",
            "{\"seed\":0,\"offset\":null}",
            "{\"seed\":0,\"offset\":2147483648}")) {
      assertThrows(JsonParseException.class, () -> gson.fromJson(seeding, Seeding.class));
    }
  }

  @Test
  void seedingAndTension() {
    FramePhoneme phoneme = new FramePhoneme("pau", 2, null, new Seeding(Integer.MIN_VALUE, -1));
    FramePhoneme clone = phoneme.clone();
    assertEquals(phoneme, clone);
    clone.seeding.offset++;
    assertNotEquals(phoneme, clone);

    FrameAudioQuery query =
        new FrameAudioQuery(new float[2], new float[2], Arrays.asList(phoneme), 1f, 48000, false);
    query.validate();
    query.tension = new float[] {-0.5f, 0.5f};
    query.validate();
    query.tension = new float[0];
    query.validate();
    query.tension = new float[] {Float.NaN, 0f};
    assertThrowsExactly(InvalidQueryException.class, query::validate);
  }

  @Test
  void test() {
    Queries.ensureCompatible(
        new Score(
            Arrays.asList(
                new Note(null, null, "", 0),
                new Note(null, (byte) 0, "ド", 0),
                new Note(null, (byte) 0, "レ", 0),
                new Note(null, (byte) 0, "ミ", 0),
                new Note(null, null, "", 0))),
        new FrameAudioQuery(
            new float[] {},
            new float[] {},
            Arrays.asList(
                new FramePhoneme("pau", 0, null),
                new FramePhoneme("d", 0, null),
                new FramePhoneme("o", 0, null),
                new FramePhoneme("r", 0, null),
                new FramePhoneme("e", 0, null),
                new FramePhoneme("m", 0, null),
                new FramePhoneme("i", 0, null),
                new FramePhoneme("pau", 0, null)),
            1f,
            24000,
            true));

    assertThrowsExactly(
        IncompatibleQueriesException.class,
        () ->
            Queries.ensureCompatible(
                new Score(
                    Arrays.asList(new Note(null, null, "", 0), new Note(null, (byte) 0, "ア", 0))),
                new FrameAudioQuery(
                    new float[] {},
                    new float[] {},
                    Arrays.asList(new FramePhoneme("pau", 0, null), new FramePhoneme("i", 0, null)),
                    1f,
                    24000,
                    true)));
  }
}
