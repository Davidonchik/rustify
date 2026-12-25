package io.github.bourdon94m.rustify.mobile;

import android.Manifest;
import android.app.NativeActivity;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;

/** The window of the app. Everything in it is drawn by the native code. */
public final class MainActivity extends NativeActivity {
    static {
        System.loadLibrary("rustify_mobile");
    }

    /** Tells the native code to let go of this activity. */
    private static native void nativeDestroyed();

    private static MainActivity front;

    @Override
    protected void onCreate(Bundle state) {
        // Before the native code starts, which may want the service at once.
        PlayerService.attach(getApplicationContext());
        super.onCreate(state);
    }

    @Override
    protected void onResume() {
        super.onResume();
        front = this;
    }

    @Override
    protected void onPause() {
        if (front == this) {
            front = null;
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        nativeDestroyed();
        super.onDestroy();
    }

    /** Asks once for the right to notify, if the app is in front. Playback does not need it. */
    static void askToNotify() {
        if (front == null || Build.VERSION.SDK_INT < 33
                || front.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                        == PackageManager.PERMISSION_GRANTED) {
            return;
        }
        SharedPreferences asked = front.getSharedPreferences("asked", Context.MODE_PRIVATE);
        if (!asked.getBoolean("notifications", false)) {
            asked.edit().putBoolean("notifications", true).apply();
            front.requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 2);
        }
    }
}
