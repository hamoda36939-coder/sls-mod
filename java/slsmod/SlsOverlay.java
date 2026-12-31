package slsmod;

import android.app.Activity;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.JavascriptInterface;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

/**
 * Minimal Java bridge: everything that must run on the UI thread lives here.
 * Every entry point is wrapped so a failure never reaches the game.
 *
 * The page is created hidden and loaded the first time it is shown, so the
 * WebView has a real size when the page measures itself. Showing it also
 * takes focus back and re-fires a resize, because a page that measured 0x0
 * would scale itself to nothing and no button could be hit.
 */
public final class SlsOverlay {
    private static final String ASSET_DIR = "betgame";
    private static final String ASSET_PAGE = ASSET_DIR + "/index.html";
    private static final String ASSET_URL = "file:///android_asset/" + ASSET_PAGE;

    private static WebView wv = null;
    private static Activity act = null;
    private static String source = "none";
    private static volatile boolean failed = false;
    private static volatile boolean loaded = false;
    private static volatile boolean touched = false;
    private static final Handler ui = new Handler(Looper.getMainLooper());

    private SlsOverlay() {}

    /**
     * 1 = asset page loaded, 2 = inline page loaded, 3 = view ready but the
     * page has not been opened yet, 0 = no view or a load error.
     */
    public static synchronized int state() {
        if (wv == null || failed) return 0;
        if ("asset".equals(source)) return 1;
        if ("inline".equals(source)) return 2;
        return 3;
    }

    /** true once the page has received a touch. */
    public static boolean touched() {
        return touched;
    }

    /** Called from the page. */
    public static final class Bridge {
        @JavascriptInterface
        public void touched() {
            touched = true;
        }
    }

    private static boolean hasAssetPage(Activity a) {
        java.io.InputStream in = null;
        try {
            in = a.getAssets().open(ASSET_PAGE);
            return in != null;
        } catch (Throwable t) {
            return false;
        } finally {
            if (in != null) {
                try { in.close(); } catch (Throwable t) { }
            }
        }
    }

    private static void tune(WebView v) {
        try {
            WebSettings s = v.getSettings();
            s.setJavaScriptEnabled(true);
            s.setDomStorageEnabled(true);
            s.setDatabaseEnabled(true);
            s.setAllowFileAccess(true);
            try { s.setAllowFileAccessFromFileURLs(true); } catch (Throwable t) { }
            try { s.setAllowUniversalAccessFromFileURLs(true); } catch (Throwable t) { }
            // 100% offline: nothing on the page can reach the network.
            try { s.setBlockNetworkLoads(true); } catch (Throwable t) { }
            // The page plays its own sounds; without this a load-time track
            // stays blocked until the first tap.
            try { s.setMediaPlaybackRequiresUserGesture(false); } catch (Throwable t) { }
            s.setCacheMode(WebSettings.LOAD_NO_CACHE);
            try { s.setBuiltInZoomControls(false); } catch (Throwable t) { }
            try { s.setSupportZoom(false); } catch (Throwable t) { }
        } catch (Throwable t) { }
        try {
            v.setBackgroundColor(Color.WHITE);
            v.setVerticalScrollBarEnabled(false);
            v.setHorizontalScrollBarEnabled(false);
            v.setFocusable(true);
            v.setFocusableInTouchMode(true);
            v.setClickable(true);
        } catch (Throwable t) { }
        // Returning false hands the event straight to the page.
        try {
            v.setOnTouchListener(new View.OnTouchListener() {
                public boolean onTouch(View view, MotionEvent e) {
                    try {
                        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) touched = true;
                    } catch (Throwable t) { }
                    return false;
                }
            });
        } catch (Throwable t) { }
        try {
            v.setWebViewClient(new WebViewClient() {
                public void onReceivedError(WebView view, int code, String desc, String url) {
                    failed = true;
                }
                public void onPageFinished(WebView view, String url) {
                    injectProbe(view);
                }
            });
        } catch (Throwable t) { }
        try {
            v.addJavascriptInterface(new Bridge(), "SlsBridge");
        } catch (Throwable t) { }
    }

    /**
     * A small corner box that turns green when the page gets a touch and
     * reports it back. Proves touch reaches the page without adb.
     */
    private static void injectProbe(WebView v) {
        try {
            String js = "(function(){"
                + "if(document.getElementById('slsprobe'))return;"
                + "var d=document.createElement('div');d.id='slsprobe';"
                + "d.style.cssText='position:fixed;left:0;top:0;width:72px;height:72px;"
                + "z-index:2147483647;background:#c0392b;opacity:.85;"
                + "border-radius:0 0 14px 0;color:#fff;font:600 12px sans-serif;"
                + "display:flex;align-items:center;justify-content:center';"
                + "d.textContent='TOUCH';"
                + "function hit(e){d.style.background='#27ae60';"
                + "try{SlsBridge.touched();}catch(x){}}"
                + "d.addEventListener('touchstart',hit,{passive:true});"
                + "d.addEventListener('mousedown',hit);"
                + "document.body.appendChild(d);"
                + "})();";
            v.evaluateJavascript(js, null);
        } catch (Throwable t) { }
    }

    /** Keep the view on top and focused; Unity may take focus back. */
    private static void grabFocus(final WebView v) {
        final Runnable r = new Runnable() {
            public void run() {
                try {
                    v.setFocusable(true);
                    v.setFocusableInTouchMode(true);
                    v.setClickable(true);
                    v.bringToFront();
                    v.requestFocus();
                } catch (Throwable t) { }
            }
        };
        try {
            ui.post(r);
            ui.postDelayed(r, 200);
            ui.postDelayed(r, 800);
            ui.postDelayed(r, 2000);
        } catch (Throwable t) { }
    }

    private static void reflow(final WebView v) {
        final Runnable r = new Runnable() {
            public void run() {
                try {
                    v.evaluateJavascript("window.dispatchEvent(new Event('resize'));", null);
                } catch (Throwable t) { }
            }
        };
        try {
            ui.postDelayed(r, 300);
            ui.postDelayed(r, 1000);
            ui.postDelayed(r, 2500);
        } catch (Throwable t) { }
    }

    public static synchronized void init(final Activity a) {
        act = a;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        if (wv == null) {
                            WebView v = new WebView(a);
                            tune(v);
                            FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.MATCH_PARENT);
                            lp.gravity = Gravity.FILL;
                            // Added last, so it sits above the Unity surface.
                            a.addContentView(v, lp);
                            v.setVisibility(WebView.GONE);
                            wv = v;
                        }
                    } catch (Throwable t) {
                        wv = null;
                        source = "none";
                        failed = true;
                    }
                }
            });
        } catch (Throwable t) {
            wv = null;
            source = "none";
            failed = true;
        }
    }

    public static synchronized void show() {
        final Activity a = act;
        final WebView v = wv;
        if (a == null || v == null) return;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        v.setVisibility(WebView.VISIBLE);
                        if (!loaded) {
                            loaded = true;
                            failed = false;
                            if (hasAssetPage(a)) {
                                source = "asset";
                                v.loadUrl(ASSET_URL);
                            } else {
                                source = "none";
                                failed = true;
                            }
                        }
                        grabFocus(v);
                        reflow(v);
                    } catch (Throwable t) {
                        failed = true;
                    }
                }
            });
        } catch (Throwable t) { }
    }

    public static synchronized void hide() {
        final WebView v = wv;
        if (v == null) return;
        try {
            ui.post(new Runnable() {
                public void run() {
                    try { v.setVisibility(WebView.GONE); } catch (Throwable t) { }
                }
            });
        } catch (Throwable t) { }
    }

    public static synchronized void toggle() {
        final WebView v = wv;
        if (v == null) return;
        if (v.getVisibility() == WebView.VISIBLE) {
            hide();
        } else {
            show();
        }
    }
}
