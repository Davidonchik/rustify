package io.github.bourdon94m.rustify.mobile;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.util.Log;

import java.nio.ByteBuffer;

/**
 * What Android shows and hears of the player: the media session, the notification, audio focus
 * and the foreground state. It decides nothing. The native code owns the queue and the sound,
 * says what to show through {@link #update}, and gets every command back.
 */
public final class PlayerService extends Service {
    static {
        System.loadLibrary("rustify_mobile");
    }

    // The numbers of Command::from_code.
    private static final int PLAY = 0;
    private static final int PAUSE = 1;
    private static final int TOGGLE = 2;
    private static final int NEXT = 3;
    private static final int PREVIOUS = 4;
    private static final int SEEK = 5;
    private static final int STOP = 6;
    private static final int FOCUS_GAIN = 7;
    private static final int FOCUS_LOSS = 8;
    private static final int FOCUS_LOSS_TRANSIENT = 9;
    private static final int FOCUS_DUCK = 10;
    private static final int FOCUS_DENIED = 11;
    private static final int NOISY = 12;

    private static native void nativeCommand(int code, long argument);

    private static final String TAG = "rustify";
    private static final String CHANNEL = "playback";
    private static final int NOTIFICATION = 1;
    /** The side of the covers the native code sends. */
    private static final int COVER = 384;

    private static final class Now {
        String title;
        String artist;
        String album;
        long duration;
        long position;
        boolean playing;
        boolean interrupted;
        Bitmap cover;
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static Context context;
    // Both belong to the main thread.
    private static PlayerService running;
    private static Now now;

    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private PowerManager.WakeLock awake;
    private boolean foreground;
    private boolean playing;
    private boolean listening;

    private final BroadcastReceiver noisy = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent intent) {
            nativeCommand(NOISY, 0);
        }
    };

    static void attach(Context app) {
        context = app;
    }

    /**
     * Called by the native player thread when something changed. A null title means that
     * nothing is loaded, a null cover that the song is the same as before.
     */
    static void update(String title, String artist, String album, long duration, long position,
            boolean playing, boolean interrupted, byte[] cover) {
        Now next = new Now();
        next.title = title;
        next.artist = artist;
        next.album = album;
        next.duration = duration;
        next.position = position;
        next.playing = playing;
        next.interrupted = interrupted;
        if (cover != null) {
            next.cover = Bitmap.createBitmap(COVER, COVER, Bitmap.Config.ARGB_8888);
            next.cover.copyPixelsFromBuffer(ByteBuffer.wrap(cover));
        }
        MAIN.post(() -> apply(next));
    }

    private static void apply(Now next) {
        boolean started = next.playing && (now == null || !now.playing);
        if (next.cover == null && now != null) {
            next.cover = now.cover;
        }
        now = next.title == null ? null : next;
        if (now == null) {
            if (running != null) {
                running.quit();
            }
            return;
        }
        if (running != null) {
            running.show();
        } else if (now.playing) {
            try {
                context.startForegroundService(new Intent(context, PlayerService.class));
            } catch (IllegalStateException e) {
                Log.w(TAG, "the service may not start now", e);
            }
        }
        if (started) {
            MainActivity.askToNotify();
        }
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public void onCreate() {
        super.onCreate();
        running = this;
        NotificationChannel channel = new NotificationChannel(
                CHANNEL, getString(R.string.playback), NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);

        session = new MediaSession(this, "Rustify");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                nativeCommand(PLAY, 0);
            }

            @Override
            public void onPause() {
                nativeCommand(PAUSE, 0);
            }

            @Override
            public void onStop() {
                nativeCommand(PAUSE, 0);
            }

            @Override
            public void onSkipToNext() {
                nativeCommand(NEXT, 0);
            }

            @Override
            public void onSkipToPrevious() {
                nativeCommand(PREVIOUS, 0);
            }

            @Override
            public void onSeekTo(long position) {
                nativeCommand(SEEK, position);
            }
        });
        session.setSessionActivity(open());
        session.setActive(true);

        audio = getSystemService(AudioManager.class);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build())
                .setOnAudioFocusChangeListener(this::focusChanged, MAIN)
                .build();
        // Without it the processor sleeps with the screen off and the next song is late.
        awake = getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rustify:playback");
        awake.setReferenceCounted(false);
    }

    private void focusChanged(int change) {
        if (change == AudioManager.AUDIOFOCUS_GAIN) {
            nativeCommand(FOCUS_GAIN, 0);
        } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
            audio.abandonAudioFocusRequest(focus);
            nativeCommand(FOCUS_LOSS, 0);
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            nativeCommand(FOCUS_LOSS_TRANSIENT, 0);
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) {
            nativeCommand(FOCUS_DUCK, 0);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        // A service started for the foreground has to get there, whatever else is true.
        enterForeground();
        if (now == null) {
            quit();
            return START_NOT_STICKY;
        }
        // The buttons of the notification.
        if (intent != null && intent.getAction() != null) {
            nativeCommand(Integer.parseInt(intent.getAction()), 0);
        }
        show();
        return START_NOT_STICKY;
    }

    /** Brings the session, the notification and the state of the service up to {@link #now}. */
    private void show() {
        MediaMetadata.Builder metadata = new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, now.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, now.artist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, now.album)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, now.cover);
        if (now.duration > 0) {
            metadata.putLong(MediaMetadata.METADATA_KEY_DURATION, now.duration);
        }
        session.setMetadata(metadata.build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                        | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP
                        | PlaybackState.ACTION_SKIP_TO_NEXT
                        | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                        | PlaybackState.ACTION_SEEK_TO)
                .setState(now.playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                        now.position, now.playing ? 1f : 0f)
                .build());

        if (now.playing) {
            if (!playing && audio.requestAudioFocus(focus)
                    != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
                nativeCommand(FOCUS_DENIED, 0);
            }
            awake.acquire();
            listen(true);
            enterForeground();
        } else {
            awake.release();
            // Headphones pulled during a call must not bring the music back aloud.
            listen(now.interrupted);
            // While another app interrupts, stay: from the background there is no way back.
            if (foreground && !now.interrupted) {
                stopForeground(STOP_FOREGROUND_DETACH);
                foreground = false;
            }
            getSystemService(NotificationManager.class).notify(NOTIFICATION, notification());
        }
        playing = now.playing;
    }

    private void enterForeground() {
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION, notification(),
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(NOTIFICATION, notification());
            }
            foreground = true;
        } catch (IllegalStateException e) {
            // Android 12 does not let every app in the background come to the front. The
            // music plays on for as long as the process is let live.
            Log.w(TAG, "cannot enter the foreground", e);
        }
    }

    private void listen(boolean on) {
        if (on == listening) {
            return;
        }
        if (on) {
            IntentFilter filter = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
            if (Build.VERSION.SDK_INT >= 33) {
                registerReceiver(noisy, filter, RECEIVER_NOT_EXPORTED);
            } else {
                registerReceiver(noisy, filter);
            }
        } else {
            unregisterReceiver(noisy);
        }
        listening = on;
    }

    private PendingIntent open() {
        return PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
    }

    private Notification.Action button(int icon, String label, int command) {
        Intent intent = new Intent(this, PlayerService.class)
                .setAction(Integer.toString(command));
        PendingIntent send = PendingIntent.getForegroundService(this, command, intent,
                PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(
                Icon.createWithResource(this, icon), label, send).build();
    }

    private Notification notification() {
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat)
                .setContentIntent(open())
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setShowWhen(false)
                .setOnlyAlertOnce(true);
        if (now == null) {
            return builder.setContentTitle(getString(R.string.app_name)).build();
        }
        return builder
                .setContentTitle(now.title)
                .setContentText(now.artist)
                .setLargeIcon(now.cover)
                .setOngoing(now.playing)
                .addAction(button(android.R.drawable.ic_media_previous, "Previous", PREVIOUS))
                .addAction(button(now.playing ? android.R.drawable.ic_media_pause
                        : android.R.drawable.ic_media_play,
                        now.playing ? "Pause" : "Play", TOGGLE))
                .addAction(button(android.R.drawable.ic_media_next, "Next", NEXT))
                .setStyle(new Notification.MediaStyle()
                        .setMediaSession(session.getSessionToken())
                        .setShowActionsInCompactView(0, 1, 2))
                .build();
    }

    /** Swiped away from the recent apps. */
    @Override
    public void onTaskRemoved(Intent rootIntent) {
        nativeCommand(STOP, 0);
        quit();
    }

    private void quit() {
        running = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        foreground = false;
        stopSelf();
    }

    @Override
    public void onDestroy() {
        if (running == this) {
            running = null;
        }
        listen(false);
        awake.release();
        audio.abandonAudioFocusRequest(focus);
        session.release();
        getSystemService(NotificationManager.class).cancel(NOTIFICATION);
        super.onDestroy();
    }
}
