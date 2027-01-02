package io.github.akshatafk.newsmetric;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.io.File;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Function;

/** The ranking on the phone itself, without a server. Each answer is {json: "..."}; the text holds an "error" when something went wrong. See engine/src/phone.rs. */
@CapacitorPlugin(name = "Engine")
public class EnginePlugin extends Plugin {

    /** There is no engine for 32-bit phones. */
    private static final boolean AVAILABLE = loadEngine();
    private final ExecutorService ranking = Executors.newSingleThreadExecutor();
    /** Stories can be read while a new ranking is made. */
    private final ExecutorService reading = Executors.newSingleThreadExecutor();

    private static boolean loadEngine() {
        try {
            System.loadLibrary("newsmetric_engine");
            return true;
        } catch (UnsatisfiedLinkError error) {
            return false;
        }
    }

    private static native String runRefresh(String database);

    private static native String runRequest(String database, String path, String body);

    @PluginMethod
    public void refresh(PluginCall call) {
        answer(call, ranking, EnginePlugin::runRefresh);
    }

    @PluginMethod
    public void request(PluginCall call) {
        String path = call.getString("path", ""), body = call.getString("body", "");
        answer(call, reading, database -> runRequest(database, path, body));
    }

    private void answer(PluginCall call, ExecutorService worker, Function<String, String> work) {
        if (!AVAILABLE) {
            call.unavailable("This phone cannot run the ranking");
            return;
        }
        // The news can be fetched again, so it stays out of the phone's backup
        String database = new File(getContext().getNoBackupFilesDir(), "news.db").getPath();
        worker.execute(() -> {
            String json = work.apply(database);
            if (json == null) call.reject("No answer from the engine");
            else call.resolve(new JSObject().put("json", json));
        });
    }

    @Override
    protected void handleOnDestroy() {
        ranking.shutdown();
        reading.shutdown();
    }
}
