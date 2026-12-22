package jr.brian.faceship;

import android.annotation.SuppressLint;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.util.Log;
import android.view.KeyEvent;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import jr.brian.faceship.cheats.CheatFiles;
import jr.brian.faceship.drivers.DriverLaunch;
import jr.brian.faceship.drivers.LaunchDriver;
import jr.brian.faceship.game.FileOwnership;
import jr.brian.faceship.game.GameLibrary;
import jr.brian.faceship.game.GameLibraryStatus;
import jr.brian.faceship.game.LibraryFeatures;
import jr.brian.faceship.ingame.InGameScreenController;
import jr.brian.faceship.ingame.SystemBackKey;
import jr.brian.faceship.settings.ScreenSetting;
import jr.brian.faceship.touch.TouchControlsController;
import jr.brian.faceship.ui.system.Cutout;
import jr.brian.faceship.ui.system.Immersive;

import org.libsdl.app.SDLActivity;

/**
 * The game, run by SDL. Its files live in the app's external files folder
 * (Android/data/jr.brian.faceship/files): extracted/ for the game, nand/ for saves, hd/pack for
 * the HD textures, and game.log for what the game prints. A Vulkan driver of the player's own
 * comes from the app-private driver store ({@link DriverLaunch}). The game itself (libmain.so)
 * is the player's copy from {@link GameLibrary}, or the one a local build bundles; without a
 * usable one this finishes at once and sends the home screen to its setup checklist, never to
 * SDL's error dialog.
 *
 * <p>The system's Back (gesture, navigation bar, the Thor's Back key) opens and closes the pause
 * overlay and never finishes the game, which could cut off a save. On Android 14 and later the
 * manifest's per-activity enableOnBackInvokedCallback hands KEYCODE_BACK from any device, the
 * built-in pad's Back key included, to {@link #backCallback} before SDL's views. Android 13 ignores
 * that attribute on an activity, so there {@link #dispatchKeyEvent} takes KEYCODE_BACK first
 * ({@link SystemBackKey}). A gamepad's Select (KEYCODE_BUTTON_SELECT) and every other button still
 * go to the game.
 */
public class GameActivity extends SDLActivity {
    private static final String TAG = "FaceShip";
    private static final String GAME_FILES = "extracted";
    private static final String SAVES = "nand";
    /** The cache folder libadrenotools keeps its own files in. */
    private static final String DRIVER_TMP = "driver";
    /** Extra game options for a development run: am start ... --es args "--vk-validation". */
    private static final String EXTRA_ARGS = "args";
    /** am start ... --es driver system|package|<store id>: this run's Vulkan driver, past the player's choice. */
    private static final String EXTRA_DRIVER = "driver";
    /** Set by the home screen when the player picks the system driver for this run after a crash. */
    public static final String EXTRA_SYSTEM_DRIVER_ONCE = "system_driver_once";
    /** How long the game stays on screen with a store driver before that start counts as good. */
    private static final long STARTUP_GRACE_MS = 20000;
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
    /** The on-screen stick and buttons, per Settings' Touch controls. */
    private TouchControlsController touchControls;
    /** Null when there is no usable game library: SDL then loads alone and this finishes. */
    private File gameLibrary;
    /** A store driver was handed to the game and its start isn't confirmed yet (set on SDL's thread). */
    private volatile boolean driverOnTrial;
    private boolean started;
    private final OnBackInvokedCallback backCallback = this::onSystemBack;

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
        // Before the first layout, so SDL's surface is made at its final size.
        if (ScreenSetting.avoidCutout(this)) {
            Cutout.keepContentClearOfCutout(this);
        }
        boolean noMods = getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_MODS, false);
        boolean forcedSingleScreen = BuildConfig.DEV_EXTRAS && getIntent() != null && getIntent().getBooleanExtra(EXTRA_SINGLE_SCREEN, false);
        boolean singleScreen = !ScreenSetting.secondScreenEnabled(ScreenSetting.useSecondScreen(this), forcedSingleScreen);
        bottomScreen = new InGameScreenController(this, noMods, singleScreen, this::quitToMods);
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback);
        touchControls = new TouchControlsController(this, bottomScreen.getState());
        bottomScreen.attachTouchLayoutEditor(touchControls.getEditable(), touchControls::editLayout);
    }

    private void onSystemBack() {
        if (bottomScreen != null) {
            bottomScreen.onSystemBack();
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (bottomScreen != null) {
            switch (SystemBackKey.action(event.getKeyCode(), event.getAction(), event.getSource(), event.isCanceled())) {
                case Back:
                    onSystemBack();
                    return true;
                case Consume:
                    return true;
                case PassOn:
                    break;
            }
        }
        return super.dispatchKeyEvent(event);
    }

    /**
     * SDL's native side asks for this when it sees Back as a key (a path the callback above
     * normally takes first); it would finish the activity, so it opens pause instead.
     */
    @Override
    public void superOnBackPressed() {
        if (bottomScreen == null) {
            super.superOnBackPressed();
            return;
        }
        onSystemBack();
    }

    @Override
    protected void onStart() {
        super.onStart();
        started = true;
        scheduleStartupCheck();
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
        started = false;
        mainHandler.removeCallbacks(confirmStartup);
        if (bottomScreen != null) {
            bottomScreen.stop();
        }
        if (touchControls != null) {
            touchControls.stop();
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
     * home screen shows). Should the game not end, the activity finishes.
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
        getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(backCallback);
        if (bottomScreen != null) {
            bottomScreen.release();
        }
        if (touchControls != null) {
            touchControls.release();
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
            "--nand", new File(home, SAVES).getAbsolutePath()));
        args.addAll(driverArguments());
        if (getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_MODS, false)) {
            args.add(NO_MODS_FLAG);
        } else {
            args.addAll(cheatArguments(home));
        }
        String extra = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_ARGS);
        if (extra != null && !extra.isBlank()) {
            args.addAll(Arrays.asList(extra.trim().split("\\s+")));
        }
        return args.toArray(new String[0]);
    }

    /**
     * The installed game's codes that are on, written by the Cheats tab. Left out of a no-mods
     * start, which is the way back after a crash, and for a library built before cheats.
     */
    private List<String> cheatArguments(File home) {
        File codes = CheatFiles.launchFile(home);
        if (codes == null || gameLibrary == null) {
            return new ArrayList<>();
        }
        if (!LibraryFeatures.runsCheats(this, gameLibrary)) {
            Log.i(TAG, "cheat codes left out: the game library was built before cheats");
            return new ArrayList<>();
        }
        Log.i(TAG, "cheat codes from " + codes.getName());
        return Arrays.asList(ENV_FLAG, "SB4_CHEATS=" + codes.getAbsolutePath());
    }

    /**
     * The game's options for the active store driver, already in app-private storage (a library
     * can't be loaded from shared storage). None for the system's driver. A development run's
     * driver extra (system, package or a store id) wins over the Settings choice.
     */
    private List<String> driverArguments() {
        List<String> none = new ArrayList<>();
        File tmp = new File(getCacheDir(), DRIVER_TMP);
        if (!tmp.isDirectory() && !tmp.mkdirs()) {
            Log.w(TAG, "no folder for the driver's own files: the system driver is used");
            return none;
        }
        String devExtra = getIntent() == null ? null : getIntent().getStringExtra(EXTRA_DRIVER);
        boolean systemOnce = getIntent() != null && getIntent().getBooleanExtra(EXTRA_SYSTEM_DRIVER_ONCE, false);
        LaunchDriver driver = DriverLaunch.prepare(this, devExtra, systemOnce);
        if (driver == null) {
            return none;
        }
        Log.i(TAG, "Vulkan driver from the store: " + driver.getId());
        driverOnTrial = true;
        mainHandler.post(this::scheduleStartupCheck);
        return Arrays.asList(
            ENV_FLAG, "SB4_ADRENOTOOLS_DRIVER=" + driver.getDir().getAbsolutePath() + "/",
            ENV_FLAG, "SB4_ADRENOTOOLS_NAME=" + driver.getLibraryName(),
            ENV_FLAG, "SB4_ADRENOTOOLS_TMP=" + tmp.getAbsolutePath() + "/",
            ENV_FLAG, "SB4_NATIVE_LIB_DIR=" + getApplicationInfo().nativeLibraryDir + "/");
    }

    /**
     * A start with a store driver counts as good once the game has stayed on screen for
     * {@link #STARTUP_GRACE_MS}; a crash before then makes the next Play ask about the driver.
     */
    private void scheduleStartupCheck() {
        mainHandler.removeCallbacks(confirmStartup);
        if (driverOnTrial && started) {
            mainHandler.postDelayed(confirmStartup, STARTUP_GRACE_MS);
        }
    }

    private final Runnable confirmStartup = () -> {
        if (driverOnTrial && mSDLThread != null && mSDLThread.isAlive()) {
            driverOnTrial = false;
            DriverLaunch.confirmStartup(this);
        }
    };
}
