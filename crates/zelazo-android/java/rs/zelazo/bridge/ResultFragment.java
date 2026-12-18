package rs.zelazo.bridge;

import android.app.Activity;
import android.app.Fragment;
import android.app.FragmentManager;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;

/** A fragment without a view that gives an activity without Java code of its own (NativeActivity) the results of the activities and permission dialogs it starts. */
public final class ResultFragment extends Fragment {
    private static final String TAG = "rs.zelazo.bridge.ResultFragment";

    private static native void nativeActivityResult(int requestCode, int resultCode, Intent data);

    private static native void nativePermissionResult(int requestCode, String[] permissions, int[] results);

    private static ResultFragment attached(Activity activity) {
        FragmentManager manager = activity.getFragmentManager();
        ResultFragment fragment = (ResultFragment) manager.findFragmentByTag(TAG);
        if (fragment == null) {
            fragment = new ResultFragment();
            manager.beginTransaction().add(fragment, TAG).commitNow();
        }
        return fragment;
    }

    public static void launch(final Activity activity, final Intent intent, final int requestCode) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                attached(activity).startActivityForResult(intent, requestCode);
            }
        });
    }

    public static void askPermissions(final Activity activity, final String[] permissions, final int requestCode) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                attached(activity).requestPermissions(permissions, requestCode);
            }
        });
    }

    @Override
    public void onActivityResult(int requestCode, int resultCode, Intent data) {
        nativeActivityResult(requestCode, resultCode, data);
        detach();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        nativePermissionResult(requestCode, permissions, results);
        detach();
    }

    // A fragment that outlives its request could not be recreated by the system after the process died (the app's loader does not know this class).
    private void detach() {
        getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
    }
}
