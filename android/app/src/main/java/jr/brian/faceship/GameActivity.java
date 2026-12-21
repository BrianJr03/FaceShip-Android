package jr.brian.faceship;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.libsdl.app.SDLActivity;

/**
 * The game, run by SDL. Its files live in the app's external files folder
 * (Android/data/jr.brian.faceship/files): extracted/ for the game, nand/ for saves, hd/pack for
 * the HD textures, and game.log for what the game prints.
 */
public class GameActivity extends SDLActivity {
    private static final String GAME_FILES = "extracted";
    private static final String SAVES = "nand";
    /** Extra game options for a development run: am start ... --es args "--vk-validation". */
    private static final String EXTRA_ARGS = "args";

    @Override
    protected String[] getLibraries() {
        return new String[] { "SDL3", "main" };
    }

    @Override
    protected String[] getArguments() {
        File home = getExternalFilesDir(null);
        if (home == null) {
            home = getFilesDir();
        }
        List<String> args = new ArrayList<>(Arrays.asList(
            "--android-home", home.getAbsolutePath(),
            "--disc", new File(home, GAME_FILES).getAbsolutePath(),
            "--nand", new File(home, SAVES).getAbsolutePath()));
        String extra = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_ARGS);
        if (extra != null && !extra.isBlank()) {
            args.addAll(Arrays.asList(extra.trim().split("\\s+")));
        }
        return args.toArray(new String[0]);
    }
}
