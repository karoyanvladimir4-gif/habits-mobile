package com.habits.mobile;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

/** Foreground service that keeps the focus timer alive and shows its chronometer. */
public class TimerService extends Service {
    public static final String ACTION_START = "com.habits.mobile.action.TIMER_START";
    public static final String ACTION_STOP = "com.habits.mobile.action.TIMER_STOP";
    private static final int NOTIFICATION_ID = 9001;
    private static final int DONE_ID = 9002;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private Runnable finishRunnable;

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null || ACTION_STOP.equals(intent.getAction())) {
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
            return START_NOT_STICKY;
        }
        String activity = intent.getStringExtra("activity");
        String phase = intent.getStringExtra("phase");
        long startedAt = intent.getLongExtra("startedAt", System.currentTimeMillis());
        long endsAt = intent.getLongExtra("endsAt", 0L);
        boolean pomodoro = intent.getBooleanExtra("pomodoro", false);
        if (activity == null || activity.isEmpty()) activity = "Фокус";
        if (phase == null) phase = "work";
        HabitsBridge.ensureChannels(this);

        PendingIntent content = null;
        Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            content = PendingIntent.getActivity(this, 9001, launch,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        }
        Intent stopIntent = new Intent(this, TimerService.class);
        stopIntent.setAction(ACTION_STOP);
        PendingIntent stop = PendingIntent.getService(this, 9003, stopIntent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);

        String phaseLabel;
        if ("break".equals(phase)) {
            phaseLabel = "Перерыв";
        } else if ("long_break".equals(phase)) {
            phaseLabel = "Длинный перерыв";
        } else {
            phaseLabel = pomodoro ? "Помидор" : "Таймер";
        }
        Notification.Builder builder = new Notification.Builder(this, HabitsBridge.CHANNEL_TIMER)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(phaseLabel + " · " + activity)
                .setContentText("Нажмите, чтобы открыть Habits")
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setCategory(Notification.CATEGORY_STOPWATCH)
                .addAction(new Notification.Action.Builder(
                        android.graphics.drawable.Icon.createWithResource(this, R.drawable.ic_notification),
                        "Стоп", stop).build());
        if (content != null) builder.setContentIntent(content);
        if (endsAt > 0) {
            builder.setWhen(endsAt);
            builder.setUsesChronometer(true);
            builder.setChronometerCountDown(true);
        } else {
            builder.setWhen(startedAt);
            builder.setUsesChronometer(true);
        }
        startForeground(NOTIFICATION_ID, builder.build());

        if (finishRunnable != null) handler.removeCallbacks(finishRunnable);
        if (endsAt > 0) {
            long delay = Math.max(0L, endsAt - System.currentTimeMillis());
            final String finalLabel = phaseLabel;
            final String finalActivity = activity;
            final PendingIntent finalContent = content;
            finishRunnable = () -> onTimerFinished(finalLabel, finalActivity, finalContent);
            handler.postDelayed(finishRunnable, delay);
        }
        return START_STICKY;
    }

    private void onTimerFinished(String phaseLabel, String activity, PendingIntent content) {
        Notification.Builder done = new Notification.Builder(this, HabitsBridge.CHANNEL_REMINDERS)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(phaseLabel + " завершён")
                .setContentText(activity)
                .setAutoCancel(true)
                .setCategory(Notification.CATEGORY_ALARM);
        if (content != null) done.setContentIntent(content);
        NotificationManager manager = getSystemService(NotificationManager.class);
        if (manager != null) manager.notify(DONE_ID, done.build());
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override
    public void onDestroy() {
        if (finishRunnable != null) handler.removeCallbacks(finishRunnable);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
