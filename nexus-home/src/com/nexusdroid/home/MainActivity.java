package com.nexusdroid.home;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.GridView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;

public class MainActivity extends Activity {
    private static class AppItem {
        String label;
        String pkg;
        Drawable icon;
    }

    private final List<AppItem> apps = new ArrayList<>();
    private GridView grid;
    private BaseAdapter adapter;
    private BroadcastReceiver pkgReceiver;

    private int dp(int v) {
        return Math.round(TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()));
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);

        grid = new GridView(this);
        grid.setBackgroundColor(Color.TRANSPARENT);
        grid.setStretchMode(GridView.STRETCH_COLUMN_WIDTH);
        grid.setVerticalSpacing(dp(20));
        grid.setHorizontalSpacing(dp(12));
        grid.setPadding(dp(36), dp(36), dp(36), dp(24));
        grid.setClipToPadding(false);
        grid.setSelector(android.R.color.transparent);
        updateColumns();

        adapter = new BaseAdapter() {
            @Override public int getCount() { return apps.size(); }
            @Override public Object getItem(int i) { return apps.get(i); }
            @Override public long getItemId(int i) { return i; }

            @Override
            public View getView(int pos, View convertView, ViewGroup parent) {
                LinearLayout cell;
                ImageView iv;
                TextView tv;
                if (convertView instanceof LinearLayout) {
                    cell = (LinearLayout) convertView;
                    iv = (ImageView) cell.getChildAt(0);
                    tv = (TextView) cell.getChildAt(1);
                } else {
                    cell = new LinearLayout(MainActivity.this);
                    cell.setOrientation(LinearLayout.VERTICAL);
                    cell.setGravity(Gravity.CENTER_HORIZONTAL);
                    cell.setPadding(dp(6), dp(8), dp(6), dp(8));

                    iv = new ImageView(MainActivity.this);
                    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(56), dp(56));
                    iv.setLayoutParams(lp);
                    iv.setScaleType(ImageView.ScaleType.FIT_CENTER);

                    tv = new TextView(MainActivity.this);
                    LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                    tlp.topMargin = dp(6);
                    tv.setLayoutParams(tlp);
                    tv.setGravity(Gravity.CENTER_HORIZONTAL);
                    tv.setTextColor(Color.WHITE);
                    tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
                    tv.setSingleLine(true);
                    tv.setEllipsize(TextUtils.TruncateAt.END);
                    tv.setShadowLayer(4f, 0f, 1.5f, 0xCC000000);

                    cell.addView(iv);
                    cell.addView(tv);
                }
                AppItem item = apps.get(pos);
                iv.setImageDrawable(item.icon);
                tv.setText(item.label);
                return cell;
            }
        };

        grid.setAdapter(adapter);
        grid.setOnItemClickListener((parent, view, pos, id) -> {
            if (pos >= 0 && pos < apps.size()) {
                Intent launch = getPackageManager().getLaunchIntentForPackage(apps.get(pos).pkg);
                if (launch != null) {
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    startActivity(launch);
                }
            }
        });
        grid.setOnItemLongClickListener((parent, view, pos, id) -> {
            if (pos >= 0 && pos < apps.size()) {
                Intent info = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS);
                info.setData(Uri.parse("package:" + apps.get(pos).pkg));
                info.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                startActivity(info);
                return true;
            }
            return false;
        });

        setContentView(grid);

        pkgReceiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context ctx, Intent intent) {
                loadApps();
            }
        };
        IntentFilter f = new IntentFilter();
        f.addAction(Intent.ACTION_PACKAGE_ADDED);
        f.addAction(Intent.ACTION_PACKAGE_REMOVED);
        f.addAction(Intent.ACTION_PACKAGE_CHANGED);
        f.addDataScheme("package");
        registerReceiver(pkgReceiver, f);

        loadApps();
    }

    private void updateColumns() {
        boolean landscape = getResources().getConfiguration().orientation == Configuration.ORIENTATION_LANDSCAPE;
        grid.setNumColumns(landscape ? 6 : 4);
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        updateColumns();
    }

    @Override
    protected void onResume() {
        super.onResume();
        loadApps();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (pkgReceiver != null) unregisterReceiver(pkgReceiver);
    }

    @Override
    public void onBackPressed() {
        // Stay cleanly on Home screen
    }

    private void loadApps() {
        PackageManager pm = getPackageManager();
        Intent query = new Intent(Intent.ACTION_MAIN);
        query.addCategory(Intent.CATEGORY_LAUNCHER);
        List<ResolveInfo> list = pm.queryIntentActivities(query, 0);

        apps.clear();
        String self = getPackageName();
        for (ResolveInfo ri : list) {
            String pkg = ri.activityInfo.packageName;
            if (pkg.equals(self)) continue;
            AppItem item = new AppItem();
            item.pkg = pkg;
            item.label = ri.loadLabel(pm).toString();
            item.icon = ri.loadIcon(pm);
            apps.add(item);
        }
        Collections.sort(apps, Comparator.comparing(a -> a.label.toLowerCase()));
        adapter.notifyDataSetChanged();
    }
}
