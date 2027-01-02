package io.github.akshatafk.newsmetric;

import android.os.Bundle;
import android.webkit.WebView;
import androidx.activity.OnBackPressedCallback;
import androidx.core.content.ContextCompat;
import com.getcapacitor.BridgeActivity;

public class MainActivity extends BridgeActivity {

    @Override
    public void onCreate(Bundle savedInstanceState) {
        registerPlugin(PagePlugin.class);
        registerPlugin(EnginePlugin.class);
        super.onCreate(savedInstanceState);
        // No white flash between the launch screen and the first page.
        getBridge().getWebView().setBackgroundColor(ContextCompat.getColor(this, R.color.page));

        // Back closes what is open and returns to the screen before. Only from the first screen does it leave the app.
        getOnBackPressedDispatcher().addCallback(
            this,
            new OnBackPressedCallback(true) {
                @Override
                public void handleOnBackPressed() {
                    WebView web = getBridge().getWebView();
                    if (web.canGoBack()) {
                        web.goBack();
                        return;
                    }
                    setEnabled(false);
                    getOnBackPressedDispatcher().onBackPressed();
                    setEnabled(true);
                }
            }
        );
    }
}
