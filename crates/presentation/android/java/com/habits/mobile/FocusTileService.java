package com.habits.mobile;

import android.content.Intent;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

import org.json.JSONObject;

/** Quick-settings tile "Фокус": starts a focus timer on next app foreground. */
public class FocusTileService extends TileService {
    @Override
    public void onStartListening() {
        super.onStartListening();
        Tile tile = getQsTile();
        if (tile != null) {
            tile.setLabel("Фокус");
            tile.setState(HabitsBridge.prefs(this).getBoolean("focus_tile_active", false)
                    ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
            tile.updateTile();
        }
    }

    @Override
    public void onClick() {
        super.onClick();
        boolean active = !HabitsBridge.prefs(this).getBoolean("focus_tile_active", false);
        HabitsBridge.prefs(this).edit().putBoolean("focus_tile_active", active).apply();
        try {
            JSONObject event = new JSONObject();
            event.put("action", active ? "start_timer" : "stop_timer");
            HabitsBridge.appendPendingAction(this, event.toString());
        } catch (Throwable ignored) {}
        Tile tile = getQsTile();
        if (tile != null) {
            tile.setState(active ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
            tile.updateTile();
        }
        try {
            Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
            if (launch != null) {
                launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                startActivityAndCollapse(launch);
            }
        } catch (Throwable ignored) {}
    }
}
