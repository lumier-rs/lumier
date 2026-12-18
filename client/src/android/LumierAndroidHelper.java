package com.lumier;

import android.app.Activity;
import android.app.Fragment;
import android.app.FragmentManager;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URLConnection;
import java.util.ArrayList;
import java.util.List;

public class LumierAndroidHelper extends Fragment {
    private static final int PICK_FILE_REQUEST = 4201;
    private static final int PERM_REQUEST = 4202;
    private static final String FRAG_TAG = "lumier_file_picker_frag";

    public LumierAndroidHelper() {
    }

    public static native void onFilePicked(String fileName, String localPath);

    public static String getLumierDirPath() {
        File dl = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS);
        if (dl == null) {
            return "/storage/emulated/0/Download/Lumier";
        }
        return new File(dl, "Lumier").getAbsolutePath();
    }

    public static void ensurePermissions(final Activity activity) {
        if (activity == null || Build.VERSION.SDK_INT < 23) {
            return;
        }
        final List<String> missing = new ArrayList<String>();
        if (Build.VERSION.SDK_INT >= 33) {
            if (activity.checkSelfPermission("android.permission.READ_MEDIA_IMAGES") != PackageManager.PERMISSION_GRANTED) {
                missing.add("android.permission.READ_MEDIA_IMAGES");
            }
        } else {
            if (activity.checkSelfPermission("android.permission.READ_EXTERNAL_STORAGE") != PackageManager.PERMISSION_GRANTED) {
                missing.add("android.permission.READ_EXTERNAL_STORAGE");
            }
            if (Build.VERSION.SDK_INT <= 29) {
                if (activity.checkSelfPermission("android.permission.WRITE_EXTERNAL_STORAGE") != PackageManager.PERMISSION_GRANTED) {
                    missing.add("android.permission.WRITE_EXTERNAL_STORAGE");
                }
            }
        }
        if (!missing.isEmpty()) {
            activity.runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    activity.requestPermissions(missing.toArray(new String[0]), PERM_REQUEST);
                }
            });
        }
    }

    public static void ensureFolders(Context context) {
        File root = new File(getLumierDirPath());
        File downloads = new File(root, "downloads");
        File stickers = new File(root, "stickers");
        downloads.mkdirs();
        stickers.mkdirs();

        if (Build.VERSION.SDK_INT >= 29 && context != null) {
            if (!downloads.exists()) {
                ensureMediaStorePlaceholder(
                        context,
                        Environment.DIRECTORY_DOWNLOADS + "/Lumier/downloads",
                        "lumier_downloads_readme.txt",
                        "Lumier downloads\n".getBytes()
                );
            }
            if (!stickers.exists()) {
                ensureMediaStorePlaceholder(
                        context,
                        Environment.DIRECTORY_DOWNLOADS + "/Lumier/stickers",
                        "lumier_stickers_readme.txt",
                        "Put sticker packs into subfolders here: stickers/<pack_name>/*.png\n".getBytes()
                );
            }
        }
    }

    private static void ensureMediaStorePlaceholder(Context context, String relPath, String fileName, byte[] data) {
        try {
            ContentResolver resolver = context.getContentResolver();
            Uri collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI;
            if (existsInMediaStore(resolver, collection, relPath, fileName, -1)) {
                return;
            }
            ContentValues values = new ContentValues();
            values.put(MediaStore.MediaColumns.DISPLAY_NAME, fileName);
            values.put(MediaStore.MediaColumns.MIME_TYPE, "text/plain");
            values.put(MediaStore.MediaColumns.RELATIVE_PATH, relPath);
            values.put(MediaStore.MediaColumns.IS_PENDING, 1);
            Uri item = resolver.insert(collection, values);
            if (item != null) {
                OutputStream os = resolver.openOutputStream(item);
                if (os != null) {
                    os.write(data);
                    os.flush();
                    os.close();
                }
                values.clear();
                values.put(MediaStore.MediaColumns.IS_PENDING, 0);
                resolver.update(item, values, null, null);
            }
        } catch (Throwable ignored) {
        }
    }

    public static String saveToLumierDownloads(Context context, String fileName, byte[] data) {
        String safeName = new File(fileName).getName();
        if (safeName == null || safeName.isEmpty()) {
            safeName = "file.bin";
        }
        File root = new File(getLumierDirPath());
        File downloads = new File(root, "downloads");
        File target = new File(downloads, safeName);

        if (target.exists() && target.length() == data.length && target.canRead()) {
            return target.getAbsolutePath();
        }

        try {
            downloads.mkdirs();
            FileOutputStream fos = new FileOutputStream(target);
            fos.write(data);
            fos.flush();
            fos.close();
            if (target.canRead()) {
                return target.getAbsolutePath();
            }
        } catch (Throwable ignored) {
        }

        if (Build.VERSION.SDK_INT >= 29 && context != null) {
            try {
                ContentResolver resolver = context.getContentResolver();
                Uri collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI;
                String relPath = Environment.DIRECTORY_DOWNLOADS + "/Lumier/downloads";
                if (!existsInMediaStore(resolver, collection, relPath, safeName, data.length)) {
                    String mime = URLConnection.guessContentTypeFromName(safeName);
                    if (mime == null) {
                        mime = "application/octet-stream";
                    }
                    ContentValues values = new ContentValues();
                    values.put(MediaStore.MediaColumns.DISPLAY_NAME, safeName);
                    values.put(MediaStore.MediaColumns.MIME_TYPE, mime);
                    values.put(MediaStore.MediaColumns.RELATIVE_PATH, relPath);
                    values.put(MediaStore.MediaColumns.IS_PENDING, 1);
                    Uri item = resolver.insert(collection, values);
                    if (item != null) {
                        OutputStream os = resolver.openOutputStream(item);
                        if (os != null) {
                            os.write(data);
                            os.flush();
                            os.close();
                        }
                        values.clear();
                        values.put(MediaStore.MediaColumns.IS_PENDING, 0);
                        resolver.update(item, values, null, null);
                    }
                }
                if (target.exists() && target.canRead()) {
                    return target.getAbsolutePath();
                }
            } catch (Throwable ignored) {
            }
        }

        return "";
    }

    private static boolean existsInMediaStore(ContentResolver resolver, Uri collection, String relPath, String displayName, long expectedSize) {
        Cursor cursor = null;
        try {
            String[] projection = new String[]{MediaStore.MediaColumns._ID, MediaStore.MediaColumns.SIZE};
            String selection = MediaStore.MediaColumns.DISPLAY_NAME + "=? AND " + MediaStore.MediaColumns.RELATIVE_PATH + " LIKE ?";
            String[] args = new String[]{displayName, relPath + "%"};
            cursor = resolver.query(collection, projection, selection, args, null);
            if (cursor != null && cursor.moveToFirst()) {
                if (expectedSize < 0) {
                    return true;
                }
                int sizeIdx = cursor.getColumnIndex(MediaStore.MediaColumns.SIZE);
                if (sizeIdx >= 0 && cursor.getLong(sizeIdx) == expectedSize) {
                    return true;
                }
            }
        } catch (Throwable ignored) {
        } finally {
            if (cursor != null) {
                cursor.close();
            }
        }
        return false;
    }

    public static void openFilePicker(final Activity activity) {
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                FragmentManager fm = activity.getFragmentManager();
                LumierAndroidHelper frag = (LumierAndroidHelper) fm.findFragmentByTag(FRAG_TAG);
                if (frag == null) {
                    frag = new LumierAndroidHelper();
                    fm.beginTransaction().add(frag, FRAG_TAG).commitNowAllowingStateLoss();
                }
                frag.launchPicker();
            }
        });
    }

    private void launchPicker() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, PICK_FILE_REQUEST);
    }

    @Override
    public void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == PICK_FILE_REQUEST && resultCode == Activity.RESULT_OK && data != null) {
            final Uri uri = data.getData();
            final Activity act = getActivity();
            if (uri != null && act != null) {
                final Context ctx = act.getApplicationContext();
                new Thread(new Runnable() {
                    @Override
                    public void run() {
                        copyUriAndNotify(ctx, uri);
                    }
                }).start();
            }
        }
    }

    private static void copyUriAndNotify(Context ctx, Uri uri) {
        String name = queryDisplayName(ctx, uri);
        if (name == null || name.isEmpty()) {
            name = "file.bin";
        }
        name = name.replace('/', '_').replace('\\', '_');
        File baseDir = new File(ctx.getCacheDir(), "lumier_picked");
        File subDir = new File(baseDir, String.valueOf(System.currentTimeMillis()));
        subDir.mkdirs();
        File outFile = new File(subDir, name);

        InputStream in = null;
        FileOutputStream out = null;
        try {
            in = ctx.getContentResolver().openInputStream(uri);
            if (in == null) {
                return;
            }
            out = new FileOutputStream(outFile);
            byte[] buf = new byte[8192];
            int len;
            while ((len = in.read(buf)) > 0) {
                out.write(buf, 0, len);
            }
            out.flush();
            onFilePicked(name, outFile.getAbsolutePath());
        } catch (Throwable ignored) {
        } finally {
            try {
                if (in != null) in.close();
            } catch (Throwable ignored) {
            }
            try {
                if (out != null) out.close();
            } catch (Throwable ignored) {
            }
        }
    }

    private static String queryDisplayName(Context ctx, Uri uri) {
        Cursor cursor = null;
        try {
            cursor = ctx.getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null);
            if (cursor != null && cursor.moveToFirst()) {
                int idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) {
                    return cursor.getString(idx);
                }
            }
        } catch (Throwable ignored) {
        } finally {
            if (cursor != null) {
                cursor.close();
            }
        }
        return null;
    }
}