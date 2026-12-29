package com.habits.mobile;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.graphics.drawable.Icon;

/** Posts a scheduled reminder notification with real action buttons. */
public class ReminderReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null) return;
        Context ctx = context.getApplicationContext();
        HabitsBridge.ensureChannels(ctx);
        String habitId = intent.getStringExtra("habitId");
        String date = intent.getStringExtra("date");
        if (habitId == null) habitId = "";
        if (date == null) date = "";
        // "Remind only if not completed": silence the notification when the
        // habit is already done or skipped in the database.
        if (!habitId.isEmpty() && HabitsDb.isFinished(ctx, habitId, date)) {
            return;
        }
        int code = intent.getIntExtra("code", 0);
        String title = intent.getStringExtra("title");
        String body = intent.getStringExtra("body");
        if (title == null) title = "Напоминание";
        if (body == null) body = "";
        String channel = intent.getStringExtra("channel");
        if (channel == null || channel.isEmpty()) {
            channel = HabitsBridge.CHANNEL_REMINDERS;
        }
        boolean actions = intent.getBooleanExtra("actions", false) && !habitId.isEmpty();

        int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
        PendingIntent open = null;
        Intent launch = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            open = PendingIntent.getActivity(ctx, code + 10000, launch, flags);
        }

        Notification.Builder builder = new Notification.Builder(ctx, channel)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(new Notification.BigTextStyle().bigText(body))
                .setAutoCancel(true)
                .setCategory(Notification.CATEGORY_REMINDER);
        if (open != null) builder.setContentIntent(open);

        if (actions) {
            Icon icon = Icon.createWithResource(ctx, R.drawable.ic_notification);
            builder.addAction(new Notification.Action.Builder(icon, "Выполнено",
                    actionIntent(ctx, code, "complete", habitId, date, title, body)).build());
            builder.addAction(new Notification.Action.Builder(icon, "+1",
                    actionIntent(ctx, code, "add1", habitId, date, title, body)).build());
            builder.addAction(new Notification.Action.Builder(icon, "Через 30 мин",
                    actionIntent(ctx, code, "snooze", habitId, date, title, body)).build());
            builder.addAction(new Notification.Action.Builder(icon, "Пропустить",
                    actionIntent(ctx, code, "skip", habitId, date, title, body)).build());
        }
        int notificationId = code != 0 ? code : Math.abs(title.hashCode() % 100000 + 1);
        NotificationManager manager = ctx.getSystemService(NotificationManager.class);
        if (manager != null) {
            manager.notify(notificationId, builder.build());
        }
        HabitsBridge.updateWidgets();
    }

    static PendingIntent actionIntent(
            Context ctx, int code, String mode, String habitId, String date, String title, String body) {
        Intent action = new Intent(ctx, NotificationActionReceiver.class);
        action.setAction("com.habits.mobile.action.NOTIFICATION_ACTION");
        action.putExtra("mode", mode);
        action.putExtra("code", code);
        action.putExtra("habitId", habitId);
        action.putExtra("date", date);
        action.putExtra("title", title);
        action.putExtra("body", body);
        return PendingIntent.getBroadcast(
                ctx, code * 10 + mode.hashCode() % 9 + 1, action,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }
}
