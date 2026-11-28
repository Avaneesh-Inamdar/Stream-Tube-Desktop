package io.github.shiroksh.streamtube;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Downloads a Stream Tube APK from GitHub Releases into a PackageInstaller
 * session and asks the user to confirm the update in the system dialog.
 */
public final class AppUpdater {
    private static final String TAG = "stream-tube-updater";
    private static final String ACTION = "io.github.shiroksh.streamtube.UPDATE_STATUS";
    private static final long MAX_APK_BYTES = 256L * 1024 * 1024;

    // Keep in sync with features::updates::status.
    private static final int DOWNLOADING = 0;
    private static final int WAITING_FOR_USER = 1;
    private static final int NEEDS_PERMISSION = 2;
    private static final int FAILED = 3; // anything else on the Rust side

    private static final ExecutorService NETWORK = Executors.newSingleThreadExecutor();
    private static volatile boolean busy;
    private static BroadcastReceiver receiver;

    private AppUpdater() {}

    public static void install(Activity activity, String url) {
        Context context = activity.getApplicationContext();
        if (!context.getPackageManager().canRequestPackageInstalls()) {
            // Android asks once per app; the user comes back and taps the button again.
            Intent settings = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + context.getPackageName()));
            try {
                activity.startActivity(settings);
            } catch (RuntimeException error) {
                Log.w(TAG, "Could not open the install permission screen", error);
            }
            deliver(NEEDS_PERMISSION, 0);
            return;
        }
        if (busy) {
            return;
        }
        busy = true;
        listen(context);
        NETWORK.execute(() -> {
            try {
                download(context, url);
            } catch (IOException | RuntimeException error) {
                Log.w(TAG, "Update failed", error);
                busy = false;
                deliver(FAILED, 0);
            }
        });
    }

    private static void download(Context context, String url) throws IOException {
        HttpURLConnection connection = (HttpURLConnection) new URL(url).openConnection();
        connection.setConnectTimeout(15000);
        connection.setReadTimeout(30000);
        connection.setInstanceFollowRedirects(true);
        connection.setRequestProperty("User-Agent", "StreamTube-Android");
        int code = connection.getResponseCode();
        if (code != HttpURLConnection.HTTP_OK) {
            connection.disconnect();
            throw new IOException("HTTP " + code);
        }
        long length = connection.getContentLengthLong();
        if (length > MAX_APK_BYTES) {
            connection.disconnect();
            throw new IOException("APK is too large");
        }

        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams params =
                new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(context.getPackageName());
        if (length > 0) {
            params.setSize(length);
        }
        int id = installer.createSession(params);
        PackageInstaller.Session session = installer.openSession(id);
        boolean committed = false;
        try {
            try (InputStream in = connection.getInputStream();
                 OutputStream out = session.openWrite("stream-tube.apk", 0, length > 0 ? length : -1)) {
                byte[] buffer = new byte[64 * 1024];
                long written = 0;
                int lastPercent = -1;
                int read;
                while ((read = in.read(buffer)) != -1) {
                    written += read;
                    if (written > MAX_APK_BYTES) {
                        throw new IOException("APK is too large");
                    }
                    out.write(buffer, 0, read);
                    if (length > 0) {
                        int percent = (int) (written * 100 / length);
                        if (percent != lastPercent) {
                            lastPercent = percent;
                            deliver(DOWNLOADING, percent);
                        }
                    }
                }
                session.fsync(out);
            } finally {
                connection.disconnect();
            }

            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // The installer adds its status extras to this intent.
                flags |= PendingIntent.FLAG_MUTABLE;
            }
            Intent status = new Intent(ACTION).setPackage(context.getPackageName());
            PendingIntent callback = PendingIntent.getBroadcast(context, id, status, flags);
            session.commit(callback.getIntentSender());
            committed = true;
        } finally {
            if (!committed) {
                session.abandon();
            }
            session.close();
        }
    }

    private static synchronized void listen(Context context) {
        if (receiver != null) {
            return;
        }
        receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                    Intent confirm = intent.getParcelableExtra(Intent.EXTRA_INTENT);
                    if (confirm != null) {
                        confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                        try {
                            context.startActivity(confirm);
                            deliver(WAITING_FOR_USER, 100);
                            return;
                        } catch (RuntimeException error) {
                            Log.w(TAG, "Could not show the install prompt", error);
                        }
                    }
                    busy = false;
                    deliver(FAILED, 0);
                    return;
                }
                // On success Android replaces and restarts the app, so this only
                // arrives for failures or when the user cancels the prompt.
                busy = false;
                if (status != PackageInstaller.STATUS_SUCCESS) {
                    Log.w(TAG, "Install status " + status + ": "
                            + intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
                    deliver(FAILED, 0);
                }
            }
        };
        IntentFilter filter = new IntentFilter(ACTION);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            context.registerReceiver(receiver, filter);
        }
    }

    private static native void deliver(int status, int percent);
}
