package slsmod;

import android.app.Activity;
import android.graphics.Color;
import android.view.Gravity;
import android.view.ViewGroup;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;

/**
 * Minimal Java bridge: everything that must run on the UI thread lives here.
 * Every entry point is wrapped so a failure never reaches the game.
 *
 * Page source order: assets/slsweb/index.html if it is in the APK, otherwise
 * the fallback HTML the native side passes in. Both load offline.
 */
public final class SlsOverlay {
    private static final String ASSET_DIR = "slsweb";
    private static final String ASSET_PAGE = ASSET_DIR + "/index.html";
    private static final String ASSET_URL = "file:///android_asset/" + ASSET_PAGE;

    private static WebView wv = null;
    private static Activity act = null;
    private static String lastHtml = null;
    private static String source = "none";

    private SlsOverlay() {}

    /** "asset", "inline" or "none" - which page the view is showing. */
    public static synchronized String source() {
        return source;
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
            s.setCacheMode(WebSettings.LOAD_NO_CACHE);
            try { s.setBuiltInZoomControls(false); } catch (Throwable t) { }
        } catch (Throwable t) { }
        try {
            v.setBackgroundColor(Color.WHITE);
            v.setVerticalScrollBarEnabled(false);
            v.setHorizontalScrollBarEnabled(false);
        } catch (Throwable t) { }
    }

    public static synchronized void init(final Activity a, final String html) {
        act = a;
        lastHtml = html;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        if (wv == null) {
                            WebView v = new WebView(a);
                            tune(v);
                            int w = (int) (a.getResources().getDisplayMetrics().widthPixels * 0.92f);
                            int h = (int) (a.getResources().getDisplayMetrics().heightPixels * 0.70f);
                            FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(w, h);
                            lp.gravity = Gravity.CENTER;
                            a.addContentView(v, lp);
                            v.setVisibility(WebView.GONE);
                            wv = v;
                        }
                        if (hasAssetPage(a)) {
                            wv.loadUrl(ASSET_URL);
                            source = "asset";
                        } else if (html != null) {
                            wv.loadDataWithBaseURL("https://slsmod.local/", html, "text/html", "utf-8", null);
                            source = "inline";
                        } else {
                            source = "none";
                        }
                    } catch (Throwable t) {
                        wv = null;
                        source = "none";
                    }
                }
            });
        } catch (Throwable t) {
            wv = null;
            source = "none";
        }
    }

    /** Re-load the page (after the assets change, or to reset it). */
    public static synchronized void reload() {
        final Activity a = act;
        if (a == null) return;
        init(a, lastHtml);
    }

    /** true when the view exists. */
    public static boolean ready() {
        return wv != null;
    }

    public static synchronized void show() {
        final Activity a = act;
        final WebView v = wv;
        if (a == null || v == null) return;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try { v.setVisibility(WebView.VISIBLE); } catch (Throwable t) { }
                }
            });
        } catch (Throwable t) { }
    }

    public static synchronized void toggle() {
        final Activity a = act;
        final WebView v = wv;
        if (a == null || v == null) return;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try {
                        v.setVisibility(v.getVisibility() == WebView.VISIBLE ? WebView.GONE : WebView.VISIBLE);
                    } catch (Throwable t) { }
                }
            });
        } catch (Throwable t) { }
    }

    public static synchronized void hide() {
        final Activity a = act;
        final WebView v = wv;
        if (a == null || v == null) return;
        try {
            a.runOnUiThread(new Runnable() {
                public void run() {
                    try { v.setVisibility(WebView.GONE); } catch (Throwable t) { }
                }
            });
        } catch (Throwable t) { }
    }
}
