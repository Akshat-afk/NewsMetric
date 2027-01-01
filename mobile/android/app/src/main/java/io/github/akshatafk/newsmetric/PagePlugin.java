package io.github.akshatafk.newsmetric;

import android.content.res.Configuration;
import android.graphics.Color;
import android.view.View;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/** Gives the strips behind the clock and the navigation buttons the colour of the page, also when the reader chose light or dark in the app. */
@CapacitorPlugin(name = "Page")
public class PagePlugin extends Plugin {

    private Integer color;

    @PluginMethod
    public void paint(PluginCall call) {
        try {
            color = Color.parseColor(call.getString("color", ""));
        } catch (IllegalArgumentException error) {
            call.reject("Not a colour");
            return;
        }
        apply();
        call.resolve();
    }

    /** Capacitor puts the theme's own colour back when the phone changes, so ours has to follow it. */
    @Override
    protected void handleOnConfigurationChanged(Configuration newConfig) {
        super.handleOnConfigurationChanged(newConfig);
        apply();
    }

    private void apply() {
        if (color == null) return;
        View window = getActivity().getWindow().getDecorView();
        window.post(() -> window.setBackgroundColor(color));
    }
}
