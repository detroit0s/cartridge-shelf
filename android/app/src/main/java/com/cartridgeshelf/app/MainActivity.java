package com.cartridgeshelf.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.AssetManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.util.Log;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;

/**
 * Cartridge Shelf on Android: starts the Cartridge Shelf backend (the same Rust program as on the
 * PC and the Raspberry Pi, shipped as libcartridge.so) and shows the shelf full screen.
 * Built-in controls are read here and handed to the page as a standard controller.
 */
public class MainActivity extends Activity {
    private static final String TAG = "CartridgeShelf";
    private static final int PORT = 47900;
    private static final String URL = "http://127.0.0.1:" + PORT + "/?console=1&android=1";

    private WebView web;
    private Process backend;
    private boolean hadFilesAccess;

    // controller state, read by the page through Android.padState()
    private final float[] buttons = new float[17];
    private final float[] axes = new float[4];
    private volatile boolean padSeen;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        WebView.setWebContentsDebuggingEnabled(true);
        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        web.setWebViewClient(new WebViewClient() {
            // the page's graphics process can be stopped by Android when memory is low: start it again
            @Override
            public boolean onRenderProcessGone(WebView view, android.webkit.RenderProcessGoneDetail detail) {
                Log.w(TAG, "render process gone, reloading");
                runOnUiThread(() -> recreate());
                return true;
            }
        });
        web.setWebChromeClient(new WebChromeClient());
        web.setBackgroundColor(0xFF0B0A14);
        web.addJavascriptInterface(new Bridge(), "Android");
        setContentView(web);
        hideSystemBars();
        // the same boot screen the shelf shows, until the backend is up (images from the APK itself)
        web.loadDataWithBaseURL("file:///android_asset/app/",
            "<body style='margin:0;height:100vh;display:grid;place-items:center;background:linear-gradient(#0a0a14,#120816)'>" +
            "<div style='display:grid;justify-items:center;gap:2.2vh;width:min(52vw,620px)'>" +
            "<img src='boot/logo.png' style='width:100%;image-rendering:pixelated'>" +
            "<div style='width:72%;height:max(6px,1vh);margin-top:3vh;background:#2a2440;box-shadow:0 0 0 2px #000'>" +
            "<i style='display:block;height:100%;width:8%;background:#ff4f7b'></i></div>" +
            "<div style='font:clamp(7px,1.3vw,12px) monospace;color:#8d88a8;letter-spacing:2px'>starting</div></div></body>",
            "text/html", "utf-8", null);

        hadFilesAccess = hasFilesAccess();
        if (!hadFilesAccess) askFilesAccess();
        new Thread(this::start, "shelf-start").start();
    }

    private void start() {
        try {
            File root = getFilesDir();
            copyAppIfUpdated(root);
            if (!portOpen()) startBackend(root);
            for (int i = 0; i < 100 && !portOpen(); i++) Thread.sleep(100);
            runOnUiThread(() -> web.loadUrl(URL));
        } catch (Exception e) {
            Log.e(TAG, "start failed", e);
            runOnUiThread(() -> web.loadData("<body style='background:#000;color:#f88;font:18px monospace'>Could not start: " + e + "</body>", "text/html", "utf-8"));
        }
    }

    /** The shelf's web files ship in the APK; copy them out once per app version. */
    private void copyAppIfUpdated(File root) throws Exception {
        long installed = getPackageManager().getPackageInfo(getPackageName(), 0).lastUpdateTime;
        SharedPreferences p = getSharedPreferences("shelf", MODE_PRIVATE);
        File app = new File(root, "app");
        if (p.getLong("copied", 0) == installed && new File(app, "index.html").exists()) return;
        deleteTree(app);
        copyAssets(getAssets(), "app", app);
        p.edit().putLong("copied", installed).apply();
    }

    private static void copyAssets(AssetManager am, String from, File to) throws Exception {
        String[] list = am.list(from);
        if (list == null || list.length == 0) {
            to.getParentFile().mkdirs();
            try (InputStream in = am.open(from); OutputStream out = new FileOutputStream(to)) {
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            }
            return;
        }
        to.mkdirs();
        for (String name : list) copyAssets(am, from + "/" + name, new File(to, name));
    }

    private static void deleteTree(File f) {
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) deleteTree(k);
        f.delete();
    }

    private void startBackend(File root) throws Exception {
        String exe = getApplicationInfo().nativeLibraryDir + "/libcartridge.so";
        ProcessBuilder pb = new ProcessBuilder(exe, "--root", root.getAbsolutePath());
        pb.environment().put("HOME", root.getAbsolutePath());
        pb.redirectErrorStream(true);
        backend = pb.start();
        final InputStream out = backend.getInputStream();
        new Thread(() -> {
            byte[] buf = new byte[4096];
            try { int n; while ((n = out.read(buf)) > 0) Log.i(TAG, new String(buf, 0, n)); } catch (Exception ignored) { }
        }, "shelf-log").start();
    }

    private static boolean portOpen() {
        try (Socket so = new Socket()) {
            so.connect(new InetSocketAddress("127.0.0.1", PORT), 150);
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    // ------------------------------------------------------------------ storage permission
    private boolean hasFilesAccess() {
        return Environment.isExternalStorageManager();
    }

    private void askFilesAccess() {
        new AlertDialog.Builder(this)
            .setTitle("Allow access to your games")
            .setMessage("Cartridge Shelf reads ROMs from the ROMs folder, SD cards and USB sticks. On the next screen, turn on \"Allow access to manage all files\".")
            .setPositiveButton("Continue", (d, w) -> {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName())));
                } catch (Exception e) {
                    startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                }
            })
            .setNegativeButton("Not now", null)
            .show();
    }

    @Override
    protected void onPause() {
        if (web != null) web.onPause();
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        // after sleep / lock screen the web view must be told to draw again, or it stays black
        if (web != null) { web.onResume(); web.resumeTimers(); web.invalidate(); }
        hideSystemBars();
        // back from an emulator app: the shelf ejects the cartridge
        if (web != null) web.evaluateJavascript("window.__androidResumed && window.__androidResumed()", null);
        // permission just granted: show the games
        if (!hadFilesAccess && hasFilesAccess()) {
            hadFilesAccess = true;
            if (portOpen()) web.loadUrl(URL);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) hideSystemBars();
    }

    private void hideSystemBars() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) {
                c.hide(WindowInsets.Type.statusBars() | WindowInsets.Type.navigationBars());
                c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            web.setSystemUiVisibility(View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }

    // ------------------------------------------------------------------ controls
    private static boolean fromPad(int source) {
        return (source & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
            || (source & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
            || (source & InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD;
    }

    /** Android key code -> standard gamepad button index (as in the browser Gamepad API). */
    private static int buttonIndex(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_BUTTON_A: return 0;
            case KeyEvent.KEYCODE_BUTTON_B: return 1;
            case KeyEvent.KEYCODE_BUTTON_X: return 2;
            case KeyEvent.KEYCODE_BUTTON_Y: return 3;
            case KeyEvent.KEYCODE_BUTTON_L1: return 4;
            case KeyEvent.KEYCODE_BUTTON_R1: return 5;
            case KeyEvent.KEYCODE_BUTTON_L2: return 6;
            case KeyEvent.KEYCODE_BUTTON_R2: return 7;
            case KeyEvent.KEYCODE_BUTTON_SELECT: return 8;
            case KeyEvent.KEYCODE_BUTTON_START: return 9;
            case KeyEvent.KEYCODE_BUTTON_THUMBL: return 10;
            case KeyEvent.KEYCODE_BUTTON_THUMBR: return 11;
            case KeyEvent.KEYCODE_DPAD_UP: return 12;
            case KeyEvent.KEYCODE_DPAD_DOWN: return 13;
            case KeyEvent.KEYCODE_DPAD_LEFT: return 14;
            case KeyEvent.KEYCODE_DPAD_RIGHT: return 15;
            case KeyEvent.KEYCODE_BUTTON_MODE: return 16;
            default: return -1;
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        int i = buttonIndex(e.getKeyCode());
        if (i >= 0 && (fromPad(e.getSource()) || KeyEvent.isGamepadButton(e.getKeyCode()))) {
            padSeen = true;
            if (e.getAction() == KeyEvent.ACTION_DOWN) buttons[i] = 1;
            else if (e.getAction() == KeyEvent.ACTION_UP) buttons[i] = 0;
            return true; // the page reads it as a controller; don't let the web view move focus
        }
        if (e.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            if (e.getAction() == KeyEvent.ACTION_UP) pressEscape();
            return true;
        }
        return super.dispatchKeyEvent(e);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent e) {
        if (fromPad(e.getSource()) && e.getAction() == MotionEvent.ACTION_MOVE) {
            padSeen = true;
            axes[0] = e.getAxisValue(MotionEvent.AXIS_X);
            axes[1] = e.getAxisValue(MotionEvent.AXIS_Y);
            axes[2] = e.getAxisValue(MotionEvent.AXIS_Z);
            axes[3] = e.getAxisValue(MotionEvent.AXIS_RZ);
            // some controllers report the D-pad as a "hat" axis instead of keys
            InputDevice dev = e.getDevice();
            if (dev != null && dev.getMotionRange(MotionEvent.AXIS_HAT_X, e.getSource()) != null) {
                float hx = e.getAxisValue(MotionEvent.AXIS_HAT_X), hy = e.getAxisValue(MotionEvent.AXIS_HAT_Y);
                buttons[14] = hx < -0.5f ? 1 : 0;
                buttons[15] = hx > 0.5f ? 1 : 0;
                buttons[12] = hy < -0.5f ? 1 : 0;
                buttons[13] = hy > 0.5f ? 1 : 0;
            }
            float lt = Math.max(e.getAxisValue(MotionEvent.AXIS_LTRIGGER), e.getAxisValue(MotionEvent.AXIS_BRAKE));
            float rt = Math.max(e.getAxisValue(MotionEvent.AXIS_RTRIGGER), e.getAxisValue(MotionEvent.AXIS_GAS));
            if (lt > 0 || buttons[6] > 0) buttons[6] = lt;
            if (rt > 0 || buttons[7] > 0) buttons[7] = rt;
            return true;
        }
        return super.dispatchGenericMotionEvent(e);
    }

    /** Back gesture / back key = Esc: opens or closes the menu (in the game too). */
    private void pressEscape() {
        web.evaluateJavascript(
            "(function(){var f=document.getElementById('emu-frame');" +
            "if(f&&document.body.classList.contains('playing')&&f.contentWindow){f.contentWindow.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',code:'Escape',bubbles:true}));}" +
            "else{document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',code:'Escape',bubbles:true}));}})()", null);
    }

    /** First installed one of these "package/activity" names. */
    private ComponentName findComponent(JSONArray names) {
        for (int i = 0; i < names.length(); i++) {
            ComponentName c = ComponentName.unflattenFromString(names.optString(i));
            if (c == null) continue;
            try { getPackageManager().getActivityInfo(c, 0); return c; } catch (Exception ignored) { }
        }
        return null;
    }

    /** Called from the page (window.Android.*). */
    private class Bridge {
        @JavascriptInterface
        public String padState() {
            StringBuilder b = new StringBuilder("{\"connected\":").append(padSeen).append(",\"buttons\":[");
            for (int i = 0; i < buttons.length; i++) { if (i > 0) b.append(','); b.append(buttons[i]); }
            b.append("],\"axes\":[");
            for (int i = 0; i < axes.length; i++) { if (i > 0) b.append(','); b.append(axes[i]); }
            return b.append("]}").toString();
        }

        /**
         * Which of these emulators is installed? {@code list} is a JSON array of candidates
         * ({"name", "c": [package/activity, ...]}). Returns the name of the first installed one, or "".
         */
        @JavascriptInterface
        public String installed(String list) {
            try {
                JSONArray a = new JSONArray(list);
                for (int i = 0; i < a.length(); i++) {
                    if (findComponent(a.getJSONObject(i).getJSONArray("c")) != null) return a.getJSONObject(i).getString("name");
                }
            } catch (Exception e) { Log.w(TAG, "installed", e); }
            return "";
        }

        /**
         * Start a game in another emulator app. {@code json}: {"path": ROM file, "emus": [candidates]}.
         * A candidate: {"name", "c": [components], "action"?, "category"?, "data"?: true,
         * "extras"?: {key: "rom" | value}, "bools"?: {key: bool}, "clear"?: true}.
         * Returns the emulator's name, or "" when none of them is installed.
         */
        @JavascriptInterface
        public String launch(String json) {
            try {
                JSONObject o = new JSONObject(json);
                File rom = new File(o.getString("path"));
                Uri uri = RomProvider.uriFor(rom);
                JSONArray emus = o.getJSONArray("emus");
                for (int i = 0; i < emus.length(); i++) {
                    JSONObject e = emus.getJSONObject(i);
                    ComponentName comp = findComponent(e.getJSONArray("c"));
                    if (comp == null) continue;
                    Intent it = new Intent(e.optString("action", Intent.ACTION_VIEW));
                    it.setComponent(comp);
                    if (e.has("category")) it.addCategory(e.getString("category"));
                    if (e.optBoolean("data")) it.setDataAndType(uri, "application/octet-stream");
                    JSONObject ex = e.optJSONObject("extras");
                    if (ex != null) for (java.util.Iterator<String> k = ex.keys(); k.hasNext(); ) {
                        String key = k.next(), v = ex.getString(key);
                        it.putExtra(key, "rom".equals(v) ? uri.toString() : v);
                    }
                    JSONObject bl = e.optJSONObject("bools");
                    if (bl != null) for (java.util.Iterator<String> k = bl.keys(); k.hasNext(); ) {
                        String key = k.next();
                        it.putExtra(key, bl.getBoolean(key));
                    }
                    it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    if (e.optBoolean("clear")) it.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
                    // the address also travels as text in extras, so grant it to the app directly too
                    grantUriPermission(comp.getPackageName(), uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    final Intent go = it;
                    runOnUiThread(() -> {
                        try { startActivity(go); } catch (Exception err) { Log.e(TAG, "launch", err); }
                    });
                    return e.getString("name");
                }
            } catch (Exception e) { Log.e(TAG, "launch", e); }
            return "";
        }

        @JavascriptInterface
        public void quit() {
            runOnUiThread(() -> moveTaskToBack(true));
        }

        @JavascriptInterface
        public void filesAccess() {
            runOnUiThread(MainActivity.this::askFilesAccess);
        }
    }

    @Override
    protected void onDestroy() {
        if (backend != null) backend.destroy();
        super.onDestroy();
    }
}
