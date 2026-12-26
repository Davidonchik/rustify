package dev.rustify.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Activity;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.Handler;
import android.os.Looper;

/**
 * Keeps playback alive when the screen is off or the app is in the background, and shows the
 * notification and the lock screen controls. The Rust side calls {@link #update} whenever the
 * track or the play state changes; the buttons come back through {@link #nativeControl}.
 */
public final class PlaybackService extends Service {
    private static final String CHANNEL = "playback";
    private static final int NOTIFICATION_ID = 1;
    private static final String EXTRA_PLAYING = "playing";
    private static final String EXTRA_TITLE = "title";
    private static final String EXTRA_ARTIST = "artist";
    private static final String EXTRA_DURATION = "duration";
    private static final String EXTRA_POSITION = "position";

    /** Implemented in Rust (crates/rustify/src/lib.rs). */
    private static native void nativeControl(int action);

    private static boolean askedForNotifications;

    private MediaSession session;
    private boolean playing;

    /**
     * Shows the controls for the loaded track, or removes them when {@code active} is false.
     * Failures (for example a background start the system refuses) are ignored: the music keeps
     * playing in the app, only the background part is missing.
     */
    public static void update(Context context, boolean active, boolean playing, String title, String artist,
                              long durationMs, long positionMs) {
        Intent intent = new Intent(context, PlaybackService.class)
                .putExtra(EXTRA_PLAYING, playing)
                .putExtra(EXTRA_TITLE, title)
                .putExtra(EXTRA_ARTIST, artist)
                .putExtra(EXTRA_DURATION, durationMs)
                .putExtra(EXTRA_POSITION, positionMs);
        try {
            if (active) {
                askForNotifications(context);
                context.startForegroundService(intent);
            } else {
                context.stopService(intent);
            }
        } catch (RuntimeException ignored) {
            // The system refused the start; see the comment above.
        }
    }

    /**
     * Android 13 and later hide the notification until the user allows it. Asked once, from the
     * activity that is in front; the answer is not needed for playback itself.
     */
    private static void askForNotifications(Context context) {
        if (askedForNotifications || Build.VERSION.SDK_INT < 33 || !(context instanceof Activity)) {
            return;
        }
        askedForNotifications = true;
        if (context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
            ((Activity) context).requestPermissions(
                    new String[] {android.Manifest.permission.POST_NOTIFICATIONS}, 1);
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        NotificationManager manager = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL, "Playback", NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        manager.createNotificationChannel(channel);

        session = new MediaSession(this, "Rustify");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                nativeControl(1);
            }

            @Override
            public void onPause() {
                nativeControl(2);
            }

            @Override
            public void onPlayPause() {
                nativeControl(0);
            }

            @Override
            public void onSkipToNext() {
                nativeControl(3);
            }

            @Override
            public void onSkipToPrevious() {
                nativeControl(4);
            }
        }, new Handler(Looper.getMainLooper()));
        session.setActive(true);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        // Must call startForeground in time, even when the intent carries nothing new.
        String title = "Rustify";
        String artist = "";
        long duration = 0;
        long position = 0;
        if (intent != null) {
            playing = intent.getBooleanExtra(EXTRA_PLAYING, false);
            title = orDefault(intent.getStringExtra(EXTRA_TITLE), title);
            artist = orDefault(intent.getStringExtra(EXTRA_ARTIST), "");
            duration = intent.getLongExtra(EXTRA_DURATION, 0);
            position = intent.getLongExtra(EXTRA_POSITION, 0);
        }

        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, duration)
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                        | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT
                        | PlaybackState.ACTION_SKIP_TO_PREVIOUS)
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, position,
                        playing ? 1f : 0f)
                .build());

        // Tapping the notification opens the app again. The activity is NativeActivity, so the
        // launch intent of the package is the one to use.
        Intent open = getPackageManager().getLaunchIntentForPackage(getPackageName());
        PendingIntent tap = PendingIntent.getActivity(this, 0, open,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification notification = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle(title)
                .setContentText(artist)
                .setContentIntent(tap)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(playing)
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()))
                .build();

        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        } else {
            startForeground(NOTIFICATION_ID, notification);
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        if (session != null) {
            session.setActive(false);
            session.release();
            session = null;
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private static String orDefault(String value, String fallback) {
        return value == null || value.isEmpty() ? fallback : value;
    }
}
