package dev.rustify.app;

import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;

/**
 * Read access to the shared music files. Android 13 and later have a permission for audio; before
 * that the storage permission covers it.
 */
public final class Storage {
    private static final int REQUEST_CODE = 2;

    private Storage() {
    }

    private static String permission() {
        return Build.VERSION.SDK_INT >= 33
                ? android.Manifest.permission.READ_MEDIA_AUDIO
                : android.Manifest.permission.READ_EXTERNAL_STORAGE;
    }

    /** Whether the app may read the shared audio files now. */
    public static boolean granted(Context context) {
        return context.checkSelfPermission(permission()) == PackageManager.PERMISSION_GRANTED;
    }

    /**
     * Asks the user. The answer does not come back to Rust: the next time the folder is chosen,
     * {@link #granted} tells.
     */
    public static void request(Context context) {
        if (context instanceof Activity) {
            ((Activity) context).requestPermissions(new String[] {permission()}, REQUEST_CODE);
        }
    }
}
