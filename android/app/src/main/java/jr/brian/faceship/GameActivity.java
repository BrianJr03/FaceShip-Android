package jr.brian.faceship;

import android.annotation.SuppressLint;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.util.Log;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

import jr.brian.faceship.game.FileOwnership;
import jr.brian.faceship.game.GameLibrary;
import jr.brian.faceship.game.GameLibraryStatus;
import jr.brian.faceship.ingame.InGameScreenController;
import jr.brian.faceship.settings.GameDriverSetting;
import jr.brian.faceship.settings.ScreenSetting;
import jr.brian.faceship.ui.system.Immersive;

import org.json.JSONException;
import org.json.JSONObject;
import org.libsdl.app.SDLActivity;

/**
 * The game, run by SDL. Its files live in the app's external files folder
 * (Android/data/jr.brian.faceship/files): extracted/ for the game, nand/ for saves, hd/pack for
 * the HD textures, driver/ for a Vulkan driver of the player's own (an AdrenoTools package:
 * meta.json and the library), and game.log for what the game prints. The game itself (libmain.so)
 * is the player's copy from {@link GameLibrary}, or the one a local build bundles; without a
 * usable one this finishes at once and sends the home screen to its setup checklist, never to
 * SDL's error dialog.
 */
public class GameActivity extends SDLActivity {
    private static final String TAG = "FaceShip";
    private static final String GAME_FILES = "extracted";
    private static final String SAVES = "nand";
    private static final String DRIVER = "driver";
    private static final String DRIVER_META = "meta.json";
    private static final String DRIVER_LIBRARY_KEY = "libraryName";
    /** Extra game options for a development run: am start ... --es args "--vk-validation". */
    private static final String EXTRA_ARGS = "args";
    /** am start ... --es driver system: the system's Vulkan driver even where driver/ has one. */
    private static final String EXTRA_DRIVER = "driver";
    private static final String SYSTEM_DRIVER = "system";
    private static final String ENV_FLAG = "--android-env";
    /** Set by the home screen's "Play without mods": this run only, the saved list unchanged. */
    public static final String EXTRA_NO_MODS = "no_mods";
    /** Development only, from the home screen's single_screen extra: lay out for one screen even with two. */
    public static final String EXTRA_SINGLE_SCREEN = "single_screen";
    private static final String NO_MODS_FLAG = "--no-mods";
    /** How long Quit to mods waits for the game to end itself before finishing the activity. */
    private static final long QUIT_TIMEOUT_MS = 6000;
    private static final String SDL_LIBRARY = "SDL3";

    private static boolean filesChecked;

    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private InGameScreenController bottomScreen;
    /** Null when there is no usable game library: SDL then loads alone and this finishes. */
    private File gameLibrary;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        GameLibraryStatus status = GameLibrary.status(this);
        gameLibrary = status instanceof GameLibraryStatus.Ready ? ((GameLibraryStatus.Ready) status).getFile() : null;
        if (gameLibrary == null) {
            Log.w(TAG, "no usable game library: " + status);
        } else if (!filesChecked) {
            // Once per :game process and before SDL loads the game, so the game never has a file
            // open while it is replaced (a recreated activity shares the running game).
            filesChecked = true;
            FileOwnership.repairAndLog(gameHome());
        }
        // Without the game, SDL loads alone, so it never reaches its own error dialog.
        super.onCreate(savedInstanceState);
        if (gameLibrary == null) {
            returnToSetup();
            return;
        }
        boolean noMods = getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_MODS, false);
        boolean forcedSingleScreen = BuildConfig.DEV_EXTRAS && getIntent() != null && getIntent().getBooleanExtra(EXTRA_SINGLE_SCREEN, false);
        boolean singleScreen = !ScreenSetting.secondScreenEnabled(ScreenSetting.useSecondScreen(this), forcedSingleScreen);
        bottomScreen = new InGameScreenController(this, noMods, singleScreen, this::quitToMods);
    }

    @Override
    protected void onStart() {
        super.onStart();
        if (bottomScreen != null) {
            bottomScreen.start();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        Immersive.hideSystemBars(getWindow());
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            Immersive.hideSystemBars(getWindow());
        }
    }

    /**
     * SDL's window style command (sent from its onCreate, and when the game changes its window)
     * resets the bars through the old system UI flags; hiding them again after it keeps the game
     * full screen whichever style the game asks for.
     */
    @Override
    protected boolean sendCommand(int command, Object data) {
        boolean sent = super.sendCommand(command, data);
        if (command == COMMAND_CHANGE_WINDOW_STYLE) {
            mainHandler.post(() -> Immersive.hideSystemBars(getWindow()));
        }
        return sent;
    }

    @Override
    protected void onStop() {
        if (bottomScreen != null) {
            bottomScreen.stop();
        }
        super.onStop();
    }

    /**
     * Finishing in onCreate skips onStart and onResume, so SDL's window and thread never start;
     * the home screen opens its setup checklist.
     */
    private void returnToSetup() {
        finish();
        startActivity(new Intent(this, HomeActivity.class)
            .putExtra(HomeActivity.EXTRA_SET_UP_GAME, true)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP));
    }

    /**
     * Quit to mods from the bottom screen: SDL's quit event, which the game takes as its own Quit
     * Game (the save it is writing finished, the settings written, then the process ends and the
     * home screen shows). Should the game not end, the activity finishes, as Back would.
     */
    private void quitToMods() {
        if (mSDLThread == null || mBrokenLibraries) {
            finish();
            return;
        }
        nativeSendQuit();
        mainHandler.postDelayed(() -> {
            if (!isFinishing()) {
                finish();
            }
        }, QUIT_TIMEOUT_MS);
    }

    @Override
    protected void onDestroy() {
        if (bottomScreen != null) {
            bottomScreen.release();
        }
        mainHandler.removeCallbacksAndMessages(null);
        super.onDestroy();
        // The game's process-wide state (SDL, Rust OnceLocks) can't start twice, so the :game
        // process ends with the game and the next Play gets a fresh one. Posted so the destroy
        // is reported first; the home screen in the main process is already showing.
        if (isFinishing()) {
            new Handler(Looper.getMainLooper()).post(() -> Process.killProcess(Process.myPid()));
        }
    }

    /**
     * SDL's own library by name; the game by its path, since the player's copy isn't in the APK's
     * library folder. Loading from app-private storage is allowed (only exec() of it is not).
     * The path is always GameLibrary's checked file, in this app's own storage or library folder.
     */
    @SuppressLint("UnsafeDynamicallyLoadedCode")
    @Override
    public void loadLibraries() {
        System.loadLibrary(SDL_LIBRARY);
        if (gameLibrary == null) {
            return;
        }
        try {
            System.load(gameLibrary.getAbsolutePath());
        } catch (UnsatisfiedLinkError e) {
            // Passed the header check but the linker refused it (damaged, missing symbols).
            Log.w(TAG, "game library failed to load", e);
            // Until a new one is imported, so Play opens setup instead of trying it again.
            GameLibrary.recordLinkFailure(this, gameLibrary);
            gameLibrary = null;
        }
    }

    /** SDL dlopens this for SDL_main; the same path as loaded above, so it is the same library. */
    @Override
    protected String getMainSharedObject() {
        return gameLibrary.getAbsolutePath();
    }

    /** The language in use as LANG has it: fr_FR.UTF-8. */
    private static String language() {
        Locale locale = Locale.getDefault();
        String country = locale.getCountry();
        return locale.getLanguage() + (country.isEmpty() ? "" : "_" + country) + ".UTF-8";
    }

    private File gameHome() {
        File home = getExternalFilesDir(null);
        return home != null ? home : getFilesDir();
    }

    @Override
    protected String[] getArguments() {
        File home = gameHome();
        List<String> args = new ArrayList<>(Arrays.asList(
            "--android-home", home.getAbsolutePath(),
            "--disc", new File(home, GAME_FILES).getAbsolutePath(),
            "--nand", new File(home, SAVES).getAbsolutePath(),
            // The app's language, which the game and its menu read from LANG as on other systems.
            ENV_FLAG, "LANG=" + language()));
        String driverChoice = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_DRIVER);
        // A development run's driver extra wins over the Settings choice.
        boolean systemDriver = driverChoice == null
            ? GameDriverSetting.useSystemDriver(this)
            : SYSTEM_DRIVER.equals(driverChoice);
        if (!systemDriver) {
            args.addAll(driverArguments(new File(home, DRIVER)));
        }
        if (getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_MODS, false)) {
            args.add(NO_MODS_FLAG);
        }
        String extra = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_ARGS);
        if (extra != null && !extra.isBlank()) {
            args.addAll(Arrays.asList(extra.trim().split("\\s+")));
        }
        return args.toArray(new String[0]);
    }

    /**
     * The game's options for the driver package in {@code source}, copied into the app's private
     * folder first (a library cannot be loaded from shared storage). None where there is none.
     */
    private List<String> driverArguments(File source) {
        List<String> none = new ArrayList<>();
        File meta = new File(source, DRIVER_META);
        if (!meta.isFile()) {
            return none;
        }
        try {
            String name = new JSONObject(new String(Files.readAllBytes(meta.toPath()), StandardCharsets.UTF_8))
                .getString(DRIVER_LIBRARY_KEY);
            // A file beside meta.json, and nothing else: the name comes from the package.
            if (name.isEmpty() || !name.equals(new File(name).getName())) {
                Log.w(TAG, "driver package not used: its library is not a file in it");
                return none;
            }
            File library = new File(source, name);
            File privateDir = new File(getFilesDir(), DRIVER);
            File privateLibrary = new File(privateDir, name);
            if (!privateDir.isDirectory() && !privateDir.mkdirs()) {
                return none;
            }
            if (privateLibrary.length() != library.length() || privateLibrary.lastModified() < library.lastModified()) {
                copy(library, privateLibrary);
            }
            File tmp = new File(getCacheDir(), DRIVER);
            if (!tmp.isDirectory() && !tmp.mkdirs()) {
                return none;
            }
            return Arrays.asList(
                ENV_FLAG, "SB4_ADRENOTOOLS_DRIVER=" + privateDir.getAbsolutePath() + "/",
                ENV_FLAG, "SB4_ADRENOTOOLS_NAME=" + name,
                ENV_FLAG, "SB4_ADRENOTOOLS_TMP=" + tmp.getAbsolutePath() + "/",
                ENV_FLAG, "SB4_NATIVE_LIB_DIR=" + getApplicationInfo().nativeLibraryDir + "/");
        } catch (IOException | JSONException e) {
            Log.w(TAG, "driver package not used", e);
            return none;
        }
    }

    private static void copy(File from, File to) throws IOException {
        try (InputStream in = new FileInputStream(from); OutputStream out = new FileOutputStream(to)) {
            in.transferTo(out);
        }
    }
}
